#!/usr/bin/env python3
"""The Hall of Meat bail score popup (`hud2/homscoring`, the "Thrasher" panel), which setup's HUD step does not prepare.

Uses the pinned upstream checkout's own HUD preparation (imported read-only, no bytecode written there):

    tools/prepare_homscoring.py --game ../game_data/skate3_x360 --assets <install>/assets \
        [--reference <the pinned upstream checkout>] [--work ../game_data/homscoring-work]

writes ASSETS/private/hud/runtime/homscoring.json and the textures it draws; `vita-bake ui` packs them. The output is
data from the user's own game: never commit it.
"""
import argparse
import shutil
import sys
from pathlib import Path

sys.dont_write_bytecode = True
MOVIE = ("data/fe/source/screens/hud2/homscoring", "homscoring.json")


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--game", type=Path, required=True)
    p.add_argument("--assets", type=Path, required=True)
    here = Path(__file__).resolve().parent.parent
    p.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    p.add_argument("--work", type=Path, default=here.parent / "game_data" / "homscoring-work")
    args = p.parse_args()

    sys.path.insert(0, str(args.reference.resolve() / "tools"))
    import prepare_hud

    prepare_hud.MOVIES = (MOVIE,)
    hud = args.assets.resolve() / "private" / "hud"
    work = args.work.resolve()
    result = prepare_hud.prepare(args.game.resolve(), work, args.assets.resolve() / "private" / "stock" / "skater-collections.json")

    textures = {s["texture"]["rgba"] for shapes in result["shapes"].values() for s in shapes if s.get("texture")}
    textures |= {f["texture"] for f in result["fonts"].values() if f and isinstance(f.get("texture"), str)}
    copied = 0
    for name in sorted(textures):
        source, target = work / name, hud / name
        if target.exists():
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
        copied += 1
    (hud / "runtime").mkdir(parents=True, exist_ok=True)
    shutil.copyfile(work / "runtime" / MOVIE[1], hud / "runtime" / MOVIE[1])
    print(f"{hud / 'runtime' / MOVIE[1]}: {len(textures)} textures, {copied} of them new")


if __name__ == "__main__":
    main()
