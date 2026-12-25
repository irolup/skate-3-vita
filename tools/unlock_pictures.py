#!/usr/bin/env python3
"""The reward screens' pictures (pros, brands, locations, challenges), which upstream's setup does not export.

The progression bank's rewards name `fe\\source\\images\\unlocks\\<name>`, only in `data/big/fedynamic.big`. This
decodes the ones `progression.json` names with upstream's own reader and adds them to the menu movie set, where
`vita-bake ui` picks them up.

    tools/unlock_pictures.py --game ../game_data/skate3_x360 --assets <install>/assets
                             [--reference <the pinned checkout>] [--work ../game_data/unlock-picture-work]

Data from the user's own game: never commit it.
"""
import argparse
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
PREFIX = "data/fe/source/images/unlocks/"


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "unlock-picture-work")
    a = ap.parse_args()
    sys.path.insert(0, str(a.reference.resolve() / "tools"))
    import prepare_menu_movies as menus

    assets = a.assets.resolve()
    movies = assets / "private/menu-movies"
    progression = json.loads((assets / "private/progression.json").read_text(encoding="utf-8"))
    rewards = progression["rewards"]
    wanted = {r["image"].replace("\\", "/").lower() for r in (rewards.values() if isinstance(rewards, dict) else rewards)
              if r.get("image") and "unlocks" in r["image"]}

    cache = a.work.resolve()
    menus.extract_project(a.game.resolve(), cache, include_dynamic=True, prefixes=(PREFIX,), update=True)
    images = menus.named_images(cache, movies, (PREFIX,))
    images = {k: v for k, v in images.items() if k in wanted}
    path = movies / "manifest.json"
    manifest = json.loads(path.read_text(encoding="utf-8"))
    manifest["images"].update(images)
    path.write_text(json.dumps(manifest), encoding="utf-8")
    size = sum((movies / v["rgba"]).stat().st_size for v in images.values())
    print(f"{path}: {len(images)} of {len(wanted)} reward pictures, {size >> 10} KiB")
    for name in sorted(wanted - set(images)):
        print(f"  not found: {name}")
    print("sizes:", sorted({(v["width"], v["height"]) for v in images.values()}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
