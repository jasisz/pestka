//! The host side of Pestka's Kompot capability (kompot.av): Kompot files
//! (Kompot version 1, file major 0, susz docs/kompot.md) written with `--brew` and read
//! with `--drink`, with the susz crate. Nothing here takes part in a
//! verdict: it pins and hashes, samples and moves lists between Pestka and
//! the file.
//!
//! Kompot rule 1: `begin` pins the executable and the Susz file (identity,
//! times, SHA-256) before Pestka reads anything, and gives back the path
//! Pestka reads the file by for the whole run: the pinned descriptor
//! itself (`/dev/fd/N`, `/proc/self/fd/N` on Linux), held open to the end
//! of the process, so what Pestka checks is the file pinned whatever
//! happens to the path it was given; `brew` and `drink` bind to the pinned
//! hashes and counts, never to the path read again; `end` verifies the
//! pins after the check, and `brew` writes only after `end` said they
//! hold.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use aver_rt::provider::{
    CapabilityProvider, ProviderBinding, ProviderContext, ProviderFault, ProviderValue,
};
use aver_rt::AverInt;
use susz::kompot::{self, Binding, Kompot, Outcome, Producer, Trace};

/// `aver capabilities main.av` prints it; it changes whenever kompot.av's
/// operations do.
pub const KOMPOT_CONTRACT_HASH: &str =
    "sha256:92b3d7b0f50dded024ac043c71fedd964e32b971a47e10b2f4b859f4ef9b27ae";

const OPERATIONS: [&str; 5] = ["Kompot.begin", "Kompot.end", "Kompot.brew", "Kompot.drink", "Kompot.carriedFrom"];

/// What `begin` pinned: the executable, the Susz file, its counts and
/// each declaration's number of constants (read from the pinned file), and
/// whether `end` verified the pins.
struct Pins {
    exe: kompot::Pin,
    susz: kompot::Pin,
    /// The path that reads the pinned Susz file itself (`Pin::fd_path`):
    /// what Pestka reads, and names to `brew` and `drink`.
    read: String,
    side: kompot::SuszSide,
    // In PRODUCER order, the declaration and a constant of its signature.
    builtin_places: Vec<Option<(u32, u32)>>,
    verified: bool,
}

static PINS: Mutex<Option<Pins>> = Mutex::new(None);

/// The names of the pinned file's records for the trap's allow-lists
/// (susz's `allow::FileSource`: MAIN read once more, without hashing),
/// read on a thread of its own from `begin` on, while Pestka reads the
/// file, when the run drinks with a sample that may not be empty.
type Early = std::thread::JoinHandle<Result<susz::allow::FileSource<'static>, String>>;
static EARLY: Mutex<Option<Early>> = Mutex::new(None);

/// Whether this run drinks (`--drink`) with a sample other than
/// `--kompot-sample 0`: only then is `FileSource` read early.
fn drinks() -> bool {
    let a: Vec<String> = std::env::args().collect();
    a.iter().any(|x| x == "--drink") && !a.windows(2).any(|w| w[0] == "--kompot-sample" && w[1].trim() == "0")
}

/// `FileSource` of the pinned file `read` (the path `begin` gave). Its
/// map lives to the end of the process.
fn file_source(read: &str) -> Result<susz::allow::FileSource<'static>, String> {
    let m = pinned(read, false, |p| {
        // SAFETY: the file is only read; a change to it shows in `end`.
        unsafe { p.susz.map() }.map_err(|e| format!("cannot read the pinned Susz file: {e}"))
    })?;
    let m: &'static [u8] = &Box::leak(Box::new(m))[..];
    susz::allow::FileSource::new(m).map_err(|e| format!("the trap's allow-lists: {e}"))
}

/// Pins the executable and the Susz file at `path`; the path that reads
/// the pinned file itself, which Pestka reads for the whole run (the
/// signature sniff included), never `path` again.
fn begin(path: &str) -> Result<String, String> {
    let exe = kompot::pin_executable().map_err(|e| format!("cannot pin the executable: {e}"))?;
    let susz = kompot::Pin::open(path).map_err(|e| format!("cannot pin {path}: {e}"))?;
    let read = susz.fd_path().map_err(|e| format!("cannot read the pinned {path}: {e}"))?;
    // SAFETY: the file is only read; a change to it shows in `end`.
    let m = unsafe { susz.map() }.map_err(|e| format!("cannot read {path}: {e}"))?;
    if !m.starts_with(b"SUSZ") && !m.ends_with(b"ZSUS") {
        return Err("--brew and --drink need a Susz file: a Kompot file is bound to one".into());
    }
    let (side, builtin_places) = file_names(&m[..]).map_err(|e| format!("{path}: {e:?}"))?;
    drop(m);
    let mut g = PINS.lock().unwrap();
    if g.is_some() {
        return Err("pinned already (Kompot.begin twice)".into());
    }
    *g = Some(Pins { exe, susz, read: read.clone(), side, builtin_places, verified: false });
    drop(g);
    if drinks() {
        let r = read.clone();
        *EARLY.lock().unwrap() = Some(std::thread::spawn(move || file_source(&r)));
    }
    Ok(read)
}

fn end() -> Result<String, String> {
    let mut g = PINS.lock().unwrap();
    let p = g.as_mut().ok_or("nothing was pinned (Kompot.begin)")?;
    p.verified = false;
    p.exe.verify()?;
    p.susz.verify()?;
    p.verified = true;
    Ok(String::new())
}

/// The pins `begin` took, for the Susz file `susz` (the path `begin` gave
/// back, which Pestka read); `verified`: only once `end` said they hold.
fn pinned<T>(susz: &str, verified: bool, f: impl FnOnce(&Pins) -> Result<T, String>) -> Result<T, String> {
    let g = PINS.lock().unwrap();
    let p = g.as_ref().ok_or("nothing was pinned (Kompot.begin)")?;
    if p.read != susz {
        return Err(format!("{susz} is not the file pinned"));
    }
    if verified && !p.verified {
        return Err("the pins were not verified after the check (Kompot.end)".into());
    }
    f(p)
}

/// Each declaration's number of constants as Pestka numbers them, against
/// the Susz file's: a read entry names a constant by that numbering.
fn same_numbering(consts: &[u64], side: &kompot::SuszSide) -> Result<(), String> {
    if consts.len() != side.decl_consts.len() {
        return Err(format!("{} declarations numbered, the Susz file has {}", consts.len(), side.decl_consts.len()));
    }
    if let Some(d) = (0..consts.len()).find(|&d| consts[d] != u64::from(side.decl_consts[d])) {
        return Err(format!(
            "declaration {d}: {} constants numbered, the Susz file declares {}",
            consts[d], side.decl_consts[d]
        ));
    }
    Ok(())
}

/// The binding aver.toml names.
pub fn binding() -> ProviderBinding {
    ProviderBinding::new("Kompot", KOMPOT_CONTRACT_HASH, OPERATIONS, Arc::new(KompotHost))
}

struct KompotHost;

fn int(n: u64) -> ProviderValue {
    ProviderValue::Int(AverInt::from(n.min(i64::MAX as u64) as i64))
}

fn ok(v: ProviderValue) -> ProviderValue {
    ProviderValue::ResultOk(Box::new(v))
}

fn err(m: String) -> ProviderValue {
    ProviderValue::ResultErr(Box::new(ProviderValue::String(m)))
}

fn bad(context: &ProviderContext) -> ProviderFault {
    ProviderFault::new("bad_call", context.operation.clone())
}

fn as_str<'a>(v: &'a ProviderValue, context: &ProviderContext) -> Result<&'a str, ProviderFault> {
    match v {
        ProviderValue::String(s) => Ok(s),
        _ => Err(bad(context)),
    }
}

fn as_i64(v: &ProviderValue, context: &ProviderContext) -> Result<i64, ProviderFault> {
    match v {
        ProviderValue::Int(n) => n.to_i64().ok_or_else(|| bad(context)),
        _ => Err(bad(context)),
    }
}

fn ints(v: &ProviderValue, context: &ProviderContext) -> Result<Vec<u64>, ProviderFault> {
    match v {
        ProviderValue::List(xs) | ProviderValue::Vector(xs) => xs
            .iter()
            .map(|x| as_i64(x, context).and_then(|n| u64::try_from(n).map_err(|_| bad(context))))
            .collect(),
        _ => Err(bad(context)),
    }
}

/// Each declaration's read entries as Pestka packs them: five 7-bit
/// digits an entry, least significant first, the characters of a string
/// (TracesPackedWhenAccepted in Check.State).
fn packed_lists(v: &ProviderValue, context: &ProviderContext) -> Result<Vec<Vec<u64>>, ProviderFault> {
    match v {
        ProviderValue::List(xs) | ProviderValue::Vector(xs) => {
            xs.iter().map(|x| unpacked(as_str(x, context)?).ok_or_else(|| bad(context))).collect()
        }
        _ => Err(bad(context)),
    }
}

/// None when the string is not whole entries of five 7-bit digits (an
/// entry below 2^35).
fn unpacked(s: &str) -> Option<Vec<u64>> {
    let b = s.as_bytes();
    if b.len() % 5 != 0 {
        return None;
    }
    b.chunks_exact(5)
        .map(|d| {
            if d.iter().any(|&x| x >= 128) {
                return None;
            }
            Some(d.iter().rev().fold(0u64, |n, &x| (n << 7) | u64::from(x)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::unpacked;

    #[test]
    fn digits_unpacked() {
        // Pestka's entryDigits: 257 -> [1, 2, 0, 0, 0]; 2^32 - 1 -> [127, 127, 127, 127, 15];
        // 2^35 - 1 -> [127; 5]
        assert_eq!(unpacked("\u{1}\u{2}\0\0\0\u{7f}\u{7f}\u{7f}\u{7f}\u{f}"), Some(vec![257, 4294967295]));
        assert_eq!(unpacked("\0\0\0\0\u{10}\u{7f}\u{7f}\u{7f}\u{7f}\u{7f}"), Some(vec![1 << 32, (1 << 35) - 1]));
        assert_eq!(unpacked(""), Some(vec![]));
        assert_eq!(unpacked("\u{1}"), None);
        assert_eq!(unpacked("\0\0\0\u{80}"), None);
    }
}

fn int_list(xs: impl IntoIterator<Item = u64>) -> ProviderValue {
    ProviderValue::List(xs.into_iter().map(int).collect())
}

/// Section 3.1's fixed list does not cover byte literals. ByteArray.mk
/// is taken from ByteArray's signature. The two operations occur as
/// constants in held terms, with admission also covered by settings.
const BYTE_BUILTINS: &[&[&str]] = &[
    &["ByteArray"], &["Array"], &["Array", "mk"], &["UInt8"], &["UInt8", "ofNat"],
];

fn builtin_names() -> impl Iterator<Item = &'static [&'static str]> {
    kompot::IMPLICIT_BUILTINS.iter().chain(BYTE_BUILTINS).copied()
}

/// As in kompot::susz_side, count constants in one pass over MAIN. While
/// the canonical name table is still live, resolve each built-in by
/// components. A signature covers its whole inductive block.
fn file_names(bytes: &[u8]) -> Result<(kompot::SuszSide, Vec<Option<(u32, u32)>>), susz::read::Failure> {
    use susz::read::{Decl, Event, File};
    let f = File::open(bytes)?;
    let mut main = f.main();
    let mut side = kompot::SuszSide::default();
    side.counts.names = f.counts[0];
    side.counts.decls = f.counts[3];
    let mut first = Vec::new();
    for event in &mut main {
        if let Event::Decl { decl, .. } = event? {
            let count = match decl {
                Decl::Inductive(i) => (i.types.len() + i.ctors.len() + i.recs.len()) as u32,
                _ => 1,
            };
            first.push(side.counts.consts);
            side.decl_consts.push(count);
            side.counts.consts += count;
        }
    }
    let places = builtin_names()
        .map(|name| susz::parts::declaring(bytes, main.state(), name).map(|d| (d, first[d as usize])))
        .collect();
    Ok((side, places))
}

/// `build`: the SHA-256 of the executable pinned by `begin`.
fn producer(version: &str, settings: &str, workers: u64, build: kompot::Hash) -> Result<Producer, String> {
    Ok(Producer {
        kernel: "pestka".into(),
        version: version.into(),
        build,
        settings: settings.as_bytes().to_vec(),
        workers,
        implicit_builtins: false,
        builtins: builtin_names().map(kompot::name).collect(),
    })
}

struct Brew {
    out: String,
    susz: String,
    version: String,
    settings: String,
    workers: u64,
    consts: Vec<u64>,
    outcomes: Vec<u64>,
    flags: Vec<u64>,
    reads: Vec<Vec<u64>>,
}

fn brew(b: Brew) -> Result<String, String> {
    let t = Instant::now();
    let (side, places, susz_sha256, build) = pinned(&b.susz, true, |p| {
        Ok((p.side.clone(), p.builtin_places.clone(), p.susz.sha256, p.exe.sha256))
    })?;
    same_numbering(&b.consts, &side)?;
    let n = b.outcomes.len();
    if n != side.counts.decls as usize || b.flags.len() != n || b.reads.len() != n {
        return Err(format!("{n} declarations checked, the Susz file has {}", side.counts.decls));
    }
    let mut outcomes = Vec::with_capacity(n);
    let mut traces = Vec::with_capacity(n);
    for (i, mut reads) in b.reads.into_iter().enumerate() {
        let o = Outcome::from_byte(b.outcomes[i] as u8)
            .filter(|o| !matches!(o, Outcome::Carried | Outcome::ToCheck))
            .ok_or_else(|| format!("declaration {i}: outcome {} cannot be brewed", b.outcomes[i]))?;
        for &r in &reads {
            if r & 3 == 3 || (r >> 2) >= u64::from(side.counts.consts) {
                return Err(format!("declaration {i}: read entry {r} names no part of a constant of the file"));
            }
        }
        // Pestka resolves the names once. Spell out the same prefix
        // dependencies for every trace, including names still absent.
        let recheck = b.flags[i] & 2 != 0;
        let mut absent = Vec::new();
        if o == Outcome::Accepted && !recheck {
            for (index, &place) in places.iter().enumerate() {
                match place {
                    Some((d, c)) if d < i as u32 => reads.push(Trace::read(c, kompot::Part::Sig)),
                    _ => absent.push(index as u32),
                }
            }
        }
        reads.sort_unstable();
        reads.dedup();
        outcomes.push(o);
        traces.push(Trace { uncarryable: false, recheck, untraced: false, reads, absent });
    }
    let k = Kompot {
        binding: Binding { susz_sha256, carried_from: [0; 32] },
        producer: producer(&b.version, &b.settings, b.workers, build)?,
        counts: side.counts,
        outcomes,
        traces,
    };
    let bytes = k.to_bytes();
    std::fs::write(&b.out, &bytes).map_err(|e| format!("cannot write {}: {e}", b.out))?;
    let recheck = k.traces.iter().filter(|t| t.recheck).count();
    let reads: usize = k.traces.iter().map(|t| t.reads.len()).sum();
    Ok(format!(
        "kompot: {}: {} bytes, {} declarations, {} read entries, {} to check again, written in {:.3} s",
        b.out,
        bytes.len(),
        n,
        reads,
        recheck,
        t.elapsed().as_secs_f64()
    ))
}

/// The Kompot file at `path`, bound to the pinned Susz file; the
/// pinned executable's hash. Only the reads of the declarations `keep`
/// picks from the outcomes are kept (`Kompot::read_keeping`).
fn read_bound(
    path: &str,
    susz: &str,
    consts: &[u64],
    keep: &mut dyn FnMut(&[Outcome]) -> Vec<bool>,
) -> Result<(Kompot, kompot::Hash), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let k = Kompot::read_keeping(&bytes, keep).map_err(|e| format!("{path}: {e:?}"))?;
    let build = pinned(susz, false, |p| {
        same_numbering(consts, &p.side)?;
        k.check_counts(&p.side.counts).map_err(|e| format!("{path}: {}", e.message))?;
        k.check_sha256(&p.susz.sha256).map_err(|e| format!("{path}: {}", e.message))?;
        Ok(p.exe.sha256)
    })?;
    Ok((k, build))
}

/// The sample of a carried file: `sample` carried declarations (-1: 1 %
/// and at least 20) by a partial Fisher-Yates over the carried ones
/// (xorshift from `seed`), as Gruszka draws its sample; the declarations
/// sampled, and how many.
fn draw(outcomes: &[Outcome], sample: i64, seed: u64) -> (Vec<bool>, usize) {
    let nd = outcomes.len();
    let mut pool: Vec<usize> = (0..nd).filter(|&d| outcomes[d] == Outcome::Carried).collect();
    let nc = pool.len();
    let want = if sample >= 0 { sample as usize } else { (nc / 100).max(20) }.min(nc);
    let mut x = seed.max(1);
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut sampled = vec![false; nd];
    for i in 0..want {
        let j = i + (rnd() % (nc - i) as u64) as usize;
        pool.swap(i, j);
        sampled[pool[i]] = true;
    }
    (sampled, want)
}

#[allow(clippy::too_many_arguments)]
fn drink(path: &str, susz: &str, version: &str, settings: &str, consts: &[u64], sample: i64, seed: i64) -> Result<Vec<Vec<u64>>, String> {
    let seed: u64 = if seed >= 0 {
        seed as u64
    } else {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1
    };
    // only the sample's reads are kept: the trap needs the sample's
    let (k, build) = read_bound(path, susz, consts, &mut |o| draw(o, sample, seed).0)?;
    let own = producer(version, settings, 0, build)?;
    let p = &k.producer;
    let mut diff = Vec::new();
    if p.kernel != own.kernel {
        diff.push(format!("kernel {}", p.kernel));
    }
    if p.build != own.build {
        diff.push("another build".to_string());
    }
    if p.settings != own.settings {
        diff.push("other settings".to_string());
    }
    if p.implicit_builtins != own.implicit_builtins || p.builtins != own.builtins {
        diff.push("other built-ins".to_string());
    }
    if !diff.is_empty() {
        return Err(format!("{path}: written by another build or with other settings ({})", diff.join(", ")));
    }
    if k.binding.carried_from == [0; 32] {
        return Err(format!("{path}: not written by susz kompot carry"));
    }
    let nd = k.outcomes.len();
    let carried: Vec<bool> = k.outcomes.iter().map(|&o| o == Outcome::Carried).collect();
    let nc = carried.iter().filter(|&&c| c).count();
    let (sampled, want) = draw(&k.outcomes, sample, seed);
    // every sampled declaration is checked with the trap (7), with its
    // allow-list derived from the pinned Susz file and K' (susz's
    // `allow`, only when the sample is not empty, walking only the
    // declarations the sample reaches): one carried by its trace with its
    // listed reads and its closure, one carried by its static key with its
    // Merkle closure
    let ds: Vec<u32> = (0..nd as u32).filter(|&d| sampled[d as usize]).collect();
    // read since `begin` when the run's arguments said it drinks
    let early = EARLY.lock().unwrap().take();
    let mut allow = if ds.is_empty() {
        // a sample that came out empty: the early reading is let go
        drop(early.map(|h| h.join()));
        Vec::new()
    } else {
        let t = Instant::now();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        pinned(susz, false, |_| Ok(()))?;
        let src = match early {
            Some(h) => h.join().map_err(|_| "the trap's allow-lists: the reading thread failed".to_string())??,
            None => file_source(susz)?,
        };
        let (lists, walked) = susz::allow::allow_lists(&src, &k, &ds, threads).map_err(|e| format!("the trap's allow-lists: {e}"))?;
        let decls = src.terms().decls();
        eprintln!(
            "kompot: allow-lists of {} declarations derived in {:.2} s ({} reads; {walked} sigs and values of {decls} declarations walked)",
            ds.len(),
            t.elapsed().as_secs_f64(),
            lists.iter().map(|x| x.len()).sum::<usize>()
        );
        lists
    }
    .into_iter();
    let by_key = (0..nd).filter(|&d| sampled[d] && k.traces[d].untraced).count();
    eprintln!(
        "kompot: {path}: {nc} of {nd} declarations carried from {} ({} by the static key alone); a sample of {want} checked with the trap, {by_key} of them carried by the static key (seed {seed})",
        susz::digest::hex(&k.binding.carried_from),
        (0..nd).filter(|&d| carried[d] && k.traces[d].untraced).count(),
    );
    let mut out = Vec::with_capacity(nd + 1);
    out.push((0..nd).map(|d| if sampled[d] { 7 } else { k.outcomes[d] as u64 }).collect());
    for d in 0..nd {
        out.push(if sampled[d] { allow.next().expect("one allow-list per sampled declaration") } else { Vec::new() });
    }
    Ok(out)
}

fn carried_from(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let k = Kompot::read(&bytes).map_err(|e| format!("{path}: {e:?}"))?;
    Ok(susz::digest::hex(&k.binding.carried_from))
}

impl CapabilityProvider for KompotHost {
    fn identity(&self) -> &str {
        "pestka.kompot-host@0.3"
    }

    fn fingerprint(&self) -> &str {
        "kompot-host-0.3"
    }

    fn invoke(&self, context: &ProviderContext, args: &[ProviderValue]) -> Result<ProviderValue, ProviderFault> {
        match (context.operation.as_str(), args) {
            ("Kompot.begin", [susz]) => Ok(match begin(as_str(susz, context)?) {
                Ok(m) => ok(ProviderValue::String(m)),
                Err(m) => err(m),
            }),
            ("Kompot.end", []) => Ok(match end() {
                Ok(m) => ok(ProviderValue::String(m)),
                Err(m) => err(m),
            }),
            ("Kompot.brew", [out, susz, version, settings, workers, consts, outcomes, flags, reads]) => {
                let b = Brew {
                    out: as_str(out, context)?.to_string(),
                    susz: as_str(susz, context)?.to_string(),
                    version: as_str(version, context)?.to_string(),
                    settings: as_str(settings, context)?.to_string(),
                    workers: as_i64(workers, context)?.max(0) as u64,
                    consts: ints(consts, context)?,
                    outcomes: ints(outcomes, context)?,
                    flags: ints(flags, context)?,
                    reads: packed_lists(reads, context)?,
                };
                Ok(match brew(b) {
                    Ok(m) => ok(ProviderValue::String(m)),
                    Err(m) => err(m),
                })
            }
            ("Kompot.drink", [kompot, susz, version, settings, consts, sample, seed]) => {
                let r = drink(
                    as_str(kompot, context)?,
                    as_str(susz, context)?,
                    as_str(version, context)?,
                    as_str(settings, context)?,
                    &ints(consts, context)?,
                    as_i64(sample, context)?,
                    as_i64(seed, context)?,
                );
                Ok(match r {
                    Ok(ls) => ok(ProviderValue::List(ls.into_iter().map(int_list).collect())),
                    Err(m) => err(m),
                })
            }
            ("Kompot.carriedFrom", [kompot]) => Ok(match carried_from(as_str(kompot, context)?) {
                Ok(h) => ok(ProviderValue::String(h)),
                Err(m) => err(m),
            }),
            _ => Err(bad(context)),
        }
    }
}

#[cfg(test)]
mod drink_tests {
    use super::*;

    /// `drink` with a sample of 0 marks nothing and derives no allow-list
    /// (nothing of susz's `allow` runs); with every carried declaration
    /// in the sample, each gets the allow-list `Allow` derives from the
    /// pinned file. The only test that pins (`begin` pins once a process).
    #[test]
    fn a_sample_of_zero_traps_nothing_and_a_full_one_every_declaration() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/susz-vectors/accept/flags.susz");
        let read = begin(path).unwrap();
        let (side, sha, build) = pinned(&read, false, |p| Ok((p.side.clone(), p.susz.sha256, p.exe.sha256))).unwrap();
        let nd = side.decl_consts.len();
        assert!(nd > 1);
        let k = Kompot {
            binding: Binding { susz_sha256: sha, carried_from: [1; 32] },
            producer: producer("v", "s", 0, build).unwrap(),
            counts: side.counts.clone(),
            outcomes: vec![Outcome::Carried; nd],
            traces: vec![Trace::default(); nd],
        };
        let kp = std::env::temp_dir().join(format!("kompot-host-drink-{}.kompot", std::process::id()));
        std::fs::write(&kp, k.to_bytes()).unwrap();
        let kp = kp.to_string_lossy().into_owned();
        let consts: Vec<u64> = side.decl_consts.iter().map(|&c| u64::from(c)).collect();
        let none = drink(&kp, &read, "v", "s", &consts, 0, 1).unwrap();
        assert_eq!(none.len(), nd + 1);
        assert!(none[0].iter().all(|&o| o == Outcome::Carried as u64));
        assert!(none[1..].iter().all(|r| r.is_empty()));
        let all = drink(&kp, &read, "v", "s", &consts, nd as i64, 1).unwrap();
        assert!(all[0].iter().all(|&o| o == 7));
        let m = std::fs::read(path).unwrap();
        let src = susz::allow::FileSource::new(&m).unwrap();
        let a = susz::allow::Allow::new(&src, &k.producer);
        for d in 0..nd {
            assert_eq!(all[d + 1], a.reads(d as u32, &k.traces[d]).unwrap(), "declaration {d}");
        }
        // a later declaration's closure holds an earlier one's sig
        assert!(all[1..].iter().any(|r| !r.is_empty()));
        let _ = std::fs::remove_file(&kp);
    }
}
