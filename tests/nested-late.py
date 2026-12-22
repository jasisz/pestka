"""Generate a Susz regression with two nested occurrences far apart.

python3 tests/nested-late.py same 200000 >late.ndjson
Use changed for the ill-typed version, or shared for two uses of one
binder record. Pack with susz pack. The final declaration is MdNest.
"""
import argparse
import json
from pathlib import Path


def generate(mode, count):
    src = Path(__file__).parent / "export/wellformed/good_nested_shared.ndjson"
    rows = [json.loads(line) for line in src.read_text().splitlines()]
    # Keep one occurrence and the earlier container before the filler.
    split = next(i for i, row in enumerate(rows) if row.get("in") == 30)
    for row in rows[:split]:
        print(json.dumps(row, separators=(",", ":")))

    expr = 164
    for i in range(count):
        name = 30 + i
        print('{"in":%d,"str":{"pre":0,"str":"Filler%d"}}' % (name, i))
        body = 0
        for _ in range(12):
            print('{"forallE":{"binderInfo":"default","body":%d,"name":0,"type":0},"ie":%d}'
                  % (body, expr))
            body = expr
            expr += 1
        print('{"axiom":{"name":%d,"levelParams":[],"type":%d,"isUnsafe":false}}'
              % (name, body))

    # A seek for the second occurrence should skip this unrelated literal.
    print(json.dumps({"ie": expr, "strVal": "z" * 65536}, separators=(",", ":")))
    expr += 1
    second, binder, app, field, block = rows[split:]
    second["in"] += count
    if mode == "changed":
        second["str"]["str"] = "y"
    binder["ie"] = expr
    binder["forallE"]["name"] = second["in"]
    app["ie"] = expr + 1
    app["app"]["arg"] = 58 if mode == "shared" else expr
    field["ie"] = expr + 2
    field["forallE"]["type"] = expr + 1
    block["inductive"]["ctors"][1]["type"] = expr + 2
    for row in (second, binder, app, field, block):
        print(json.dumps(row, separators=(",", ":")))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["same", "changed", "shared"])
    parser.add_argument("count", type=int)
    args = parser.parse_args()
    generate(args.mode, args.count)
