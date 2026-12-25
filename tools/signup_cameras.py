#!/usr/bin/env python3
"""The sign-up cards' cameras, for `vita-bake career`.

Retail's sign-up card (FE screen 0x1B, 825EDCE8) moves the camera to the challenge's own shot when the row has the flag
0xA972EAEFC6C106B6: position, view direction and field of view (degrees) from the row. Setup's challenges.json has none
of these. This runs upstream's own `challenges.export` and reads them from the rows it walks.

    tools/signup_cameras.py --game ../game_data/skate3_x360 [--dlc <the DLC packages folder>] --assets <install>/assets
                            [--reference <the pinned checkout>] [--work ../game_data/signup-camera-work]

writes ASSETS/private/signup-cameras.json: {"format", "version", "cameras": {id: [x, y, z, dx, dy, dz, fov]}}. Data
from the user's own game: never commit it.
"""
import argparse
import json
import struct
import sys
from pathlib import Path

sys.dont_write_bytecode = True
from player_inputs import dlc_folder  # noqa: E402

FORMAT = "skate-vita.signup-cameras"
FLAG = "Hash_A972EAEFC6C106B6"
POSITION = "Hash_B4F74CB7A94FC13B"
DIRECTION = "Hash_D94A3802549310F3"
FOV = "Hash_9BAF23F097645AB2"


def floats(field, count):
    return struct.unpack(f">{count}f", bytes.fromhex(field["data"])[: 4 * count])


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--dlc", type=Path, help="the DLC packages folder (default: `dlc` next to the disc; none: the disc's challenges only)")
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "signup-camera-work")
    a = ap.parse_args()
    reference = a.reference.resolve()
    sys.path[:0] = [str(reference / "tools"), str(reference), str(reference / "tools/vendor/university/tools/vanilla_map_extraction/tools")]
    from asset_pipeline import challenges, dlc as dlc_packages

    work = a.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    dlc = dlc_folder(a.game, a.dlc)
    bigs = dlc_packages.extract_bigs(dlc, work / "dlc") if dlc else []
    rows = {}
    chain = challenges.chain

    def watched(table, cls, key):
        fields, walked = chain(table, cls, key)
        if cls == challenges.CHALLENGE:
            rows[key] = fields
        return fields, walked

    challenges.chain = watched
    challenges.export(a.game.resolve(), {}, bigs, work / "challenges", work / "challenges.json", None, lambda *_: None)
    cameras = {}
    for key, fields in sorted(rows.items()):
        if fields.get(FLAG, {}).get("data", "")[:2] != "01" or not all(f in fields for f in (POSITION, DIRECTION, FOV)):
            continue
        cameras[key] = [round(v, 5) for v in (*floats(fields[POSITION], 3), *floats(fields[DIRECTION], 3), *floats(fields[FOV], 1))]
    target = a.assets / "private" / "signup-cameras.json"
    target.write_text(json.dumps({"format": FORMAT, "version": 1, "cameras": cameras}), encoding="utf-8")
    print(f"wrote {target}: {len(cameras)} cameras of {len(rows)} rows")
    return 0


if __name__ == "__main__":
    sys.exit(main())
