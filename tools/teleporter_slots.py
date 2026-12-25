#!/usr/bin/env python3
"""Where each teleporter puts the skater, for `vita-bake ui` (Phase 5 C11).

Setup's `teleporters.json` gives each exit the matrix of its locator. A retail location record also has child slots
(setup's `teleports.locator_slots`, research b989: the race starts use them), and every disc teleporter's exit locator
has one: a few metres clear of the arriving trigger, and for Skate School's "Back to the top" back at the school, where
the locator's own point is under the finish of the course. This tool reads slot 0 of each exit with setup's reader
(imported read-only from the reference checkout, no bytecode written there):

    tools/teleporter_slots.py --game ../game_data/skate3_x360 --assets <install>/assets \
        [--reference <the pinned upstream checkout>]

writes ASSETS/private/teleporter-slots.json: {"format", "version", "exits": {id: {exit index: matrix}}}. Exits without
a slot (and DLC ones, not read here) keep their locator. The output is data from the user's own game: never commit it.
"""
import argparse
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
FORMAT = "skate-vita.teleporter-slots"
VERSION = 1


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    a = ap.parse_args()
    reference = a.reference.resolve()
    sys.path[:0] = [str(reference / "tools"), str(reference),
                    str(reference / "tools/vendor/university/tools/vanilla_map_extraction/tools")]
    from asset_pipeline.teleports import locator_slots

    slots = {}
    districts = {}
    for path in sorted(next(a.game.resolve().rglob("global_locators")).rglob("*.rx2")):
        districts.setdefault(path.parent.name.casefold(), []).append(path)
    doc = json.loads((a.assets / "private" / "teleporters.json").read_text(encoding="utf-8"))
    out, kept = {}, []
    for t in doc["teleporters"]:
        for index, e in enumerate(t["exits"]):
            key = (e["district"].casefold(), e["locator"])
            if key not in slots:
                found = (locator_slots(p.read_bytes(), key[1]) for p in districts.get(key[0], []))
                slots[key] = next((s for s in found if s), None)
            if slots[key]:
                out.setdefault(t["id"], {})[str(index)] = slots[key][0]
            else:
                kept.append(t["id"])
    target = a.assets / "private" / "teleporter-slots.json"
    target.write_text(json.dumps({"format": FORMAT, "version": VERSION, "exits": out}), encoding="utf-8")
    print(f"wrote {target}: {sum(map(len, out.values()))} exits at their slot"
          + (f"; no slot: {', '.join(kept)}" if kept else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main())
