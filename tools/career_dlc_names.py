#!/usr/bin/env python3
"""The state and handler names of the DLC progression graphs, for `vita-bake career` (Phase 5 C3).

Upstream setup (PR #68 `06f27a5c`, `tools/asset_pipeline/progression.py` `graphs()`) names each graph state and
handler from its record's `Name` field. In the DLC progression banks the vault converter leaves that field keyed by
its hash, `Hash_942AB8AEE4B414ED` (hash64 of "Name"), so setup falls back to the record keys: every DLC graph's states
and messages come out as `Hash_...`, none is `initial`, the graph never starts, and a new career with DLC installed
waits for ever behind the first DLC graph (docs/phase5-results/C2.md). This tool reads the DLC banks with setup's own
converter (imported read-only from the reference checkout, no bytecode written there) and writes the names:

    tools/career_dlc_names.py --game ../game_data/skate3_x360 [--dlc <the DLC packages folder>] \
        --assets <install>/assets [--reference ../skate-3-rust-engine] [--work ../game_data/career-dlc-work]

writes ASSETS/private/progression-dlc-names.json: {"format", "version", "names": {"Hash_<record key>": "<name>"}}.
Without DLC packages it writes an empty map. The output is data from the user's own packages: never commit it.
"""
import argparse
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
from player_inputs import dlc_folder  # noqa: E402

FORMAT = "skate-vita.progression-dlc-names"
VERSION = 1
NAME_FIELD_HASHED = "Hash_942AB8AEE4B414ED"


def names(reference: Path, game: Path, dlc: Path, work: Path) -> dict:
    sys.path.insert(0, str(reference / "tools"))
    sys.path.insert(0, str(reference))
    from asset_pipeline import dlc as dlc_packages
    from asset_pipeline.progression import PROGRESSION_BANKS, STATE_CLASS, HANDLER_CLASS
    from asset_pipeline.teleporters import _sources
    from asset_pipeline.vlt import convert

    work.mkdir(parents=True, exist_ok=True)
    names_txt = (reference / "tools/asset_pipeline/names.txt").read_text(encoding="utf-8").splitlines()
    schema = work / "schema"
    if not (schema / "data/db/skaterschema.vlt").is_file():
        disc = next(a for _, a in _sources(game, ()))
        disc.extract_entries([e for e in disc.entries if Path(e.path).name.lower() in {"skaterschema.bin", "skaterschema.vlt"}], schema)
    out, seen = {}, set()
    bigs = dlc_packages.extract_bigs(dlc, work / "bigs")
    for index, (source, archive) in enumerate(_sources(game, bigs)):
        if source == "disc":
            continue
        entries = {e.path.replace("\\", "/").lower(): e for e in archive.entries}
        for path in sorted(p for p in entries if p.startswith(PROGRESSION_BANKS) and p.endswith(".vlt") and p[:-4] + ".bin" in entries):
            bank = Path(path).stem
            if bank in seen:
                continue
            seen.add(bank)
            stem = work / f"bank{index}" / bank
            stem.parent.mkdir(parents=True, exist_ok=True)
            stem.with_suffix(".vlt").write_bytes(archive.read(entries[path]))
            stem.with_suffix(".bin").write_bytes(archive.read(entries[path[:-4] + ".bin"]))
            rows = convert(schema / "data/db/skaterschema", stem, names_txt)["collections"]
            found = 0
            for row in rows:
                field = row["fields"].get(NAME_FIELD_HASHED) or {}
                if row["class"] in (STATE_CLASS, HANDLER_CLASS) and row["key"].startswith("Hash_") and field.get("data"):
                    out[row["key"]] = field["data"]
                    found += 1
            print(f"{bank} ({source}): {found} state and handler names")
    return out


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--dlc", type=Path, help="the DLC packages folder (default: `dlc` next to the disc; none: an empty map)")
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "career-dlc-work")
    a = ap.parse_args()
    dlc = dlc_folder(a.game, a.dlc)
    found = names(a.reference.resolve(), a.game.resolve(), dlc, a.work.resolve()) if dlc else {}
    target = a.assets / "private" / "progression-dlc-names.json"
    target.write_text(json.dumps({"format": FORMAT, "version": VERSION, "names": found}, indent=1, sort_keys=True), encoding="utf-8")
    print(f"wrote {target}: {len(found)} names")
    return 0


if __name__ == "__main__":
    sys.exit(main())
