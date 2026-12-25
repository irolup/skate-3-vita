#!/usr/bin/env python3
"""The own the lot activities, for `vita-bake career` (Phase 5 CL1; upstream 3a099ce9).

Upstream setup exports the activities (`freeskate_activities`) and each lot's list of them (`own_the_lots`), but not a lot's
sign-up scenes, which the game plays before its first activity. This runs upstream's own `challenges.export` with one patch
in memory (the checkout is not touched, no bytecode written) that adds them, and writes the activities as the Vita's rows:
the activity's type and target score at the top, its solo objectives as the owned ones when it lists any (the Vita has one player), its lot and
the lot's sign-up scenes.

    tools/otl_activities.py --game ../game_data/skate3_x360 --assets <install>/assets [--reference <the pinned checkout>]
                            [--work ../game_data/otl-work]

writes ASSETS/private/otl-activities.json: {"format", "version", "otl_activities": [row]}. Data from the user's own game: never commit it.
"""
import argparse
import json
import sys
import types
from pathlib import Path

sys.dont_write_bytecode = True
FORMAT = "skate-vita.otl-activities"
VERSION = 1


def patched_module(reference: Path):
    path = reference / "tools/asset_pipeline/challenges.py"
    source = path.read_text(encoding="utf-8")
    edits = [
        # a lot's sign-up scenes (the native AddSignupPresentationEventsToGroup 8255CB68 reads this field)
        ("            title_id=title_id, title=text.get(title_id) if title_id else None,\n"
         "            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None, location=location,\n",
         "            title_id=title_id, title=text.get(title_id) if title_id else None,\n"
         "            sign_up_events=decoded_events(fields.get('Hash_96A46E5F831631C6'), bank_binary, *(v[1] for v in origin.values() if v[1] is not bank_binary)),\n"
         "            description_id=(fields.get(DESCRIPTION) or {}).get('data') or None, location=location,\n"),
    ]
    for old, new in edits:
        if source.count(old) != 1:
            raise SystemExit(f"upstream challenges.py changed: `{old[:50]}` found {source.count(old)} times")
        source = source.replace(old, new)
    module = types.ModuleType("asset_pipeline.challenges")
    module.__package__ = "asset_pipeline"
    module.__file__ = str(path)
    sys.modules["asset_pipeline.challenges"] = module
    exec(compile(source, str(path), "exec"), module.__dict__)
    return module


def vita_row(row: dict) -> dict:
    """A `freeskate_activities` row as `vita-bake career` reads it."""
    row = dict(row, family="otl")
    activity = row.pop("activity") or {}
    row["activity_type"] = activity.get("type")
    row["target_score"] = activity.get("required_points")
    if activity.get("objectives_solo"):
        # freeskate_ol_simultaneous_trick setup_code @24-49: with one player the group is remade from ObjectivesSolo
        row["objectives"] = dict(row["objectives"], owned=activity["objectives_solo"])
    return row


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "otl-work")
    a = ap.parse_args()
    reference = a.reference.resolve()
    sys.path[:0] = [str(reference / "tools"), str(reference), str(reference / "tools/vendor/university/tools/vanilla_map_extraction/tools")]
    import asset_pipeline  # noqa: F401  (the package; challenges is replaced below)
    module = patched_module(reference)
    out = a.work / "challenges.json"
    a.work.mkdir(parents=True, exist_ok=True)
    skipped = []
    module.export(a.game.resolve(), {}, [], a.work, out, None, skipped.append)
    doc = json.loads(out.read_text(encoding="utf-8"))
    rows = [vita_row(row) for row in doc["freeskate_activities"]]
    # The graph plays the parent's sign-up scenes before its first activity (freeskate_ol show_nis)
    lots = {child["id"]: lot for lot in doc.get("own_the_lots", []) for child in lot["children"]}
    for row in rows:
        lot = lots.get(row["id"])
        if lot and isinstance(lot.get("sign_up_events"), list):
            row["lot"], row["sign_up_events"] = lot["id"], lot["sign_up_events"]
    target = a.assets / "private" / "otl-activities.json"
    target.write_text(json.dumps({"format": FORMAT, "version": VERSION, "otl_activities": rows}), encoding="utf-8")
    print(f"wrote {target}: {len(rows)} activities, {sum('lot' in r for r in rows)} with their lot's sign-up scenes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
