#!/usr/bin/env python3
"""Exports the original front-end movies the Vita's menus use (R2), as skate-3-rust-engine's setup does.

The export is the reference checkout's `tools/prepare_menu_movies.py` (`prepare` and `install`),
run with its menu roots plus the screens the Vita's own hosts need: the manual meter, the trick
analyzer, the replay editor and its help, the Object Dropper and its Quick Menu, the shared browser (My Parks) and Park
Setup. It follows every cross-movie import, as retail's load
queue does, and installs the verified set as `<assets>/private/menu-movies/` (the format the
engine's APT player reads; `vita-bake ui` packs it). The reference's scripts and its vendored UI
extractor are imported from the checkout, read-only (no bytecode is written there). The output is
copyrighted data from the user's own disc: it stays in the private prepared folder.

    tools/prepare_menu_screens.py --game ../game_data/skate3_x360 --assets $INSTALL/assets
"""
import argparse
import sys
from pathlib import Path

sys.dont_write_bytecode = True
from player_inputs import dlc_folder  # noqa: E402

# The screens the Vita's hosts drive beside the reference's menu roots (data/fe/ relative).
VITA_ROOTS = (
    'source/screens/hud2/manualmeter',
    'source/screens/hud2/trickanalyser',
    'source/screens/replay2/replay_editor2',
    'source/screens/replay2/replay_help',
    'source/screens/objectdropper/objectdropper',
    'source/screens/objectdropper/objectquickmenu',
    'source/screens/browser/browser',
    'source/screens/skatepark/parksetup',
    'source/screens/cas/createskater',
    'source/screens/TeamSkater_Selection/team_management',
)

# Runtime images the Vita's own screens load by name, beyond the reference's.
VITA_IMAGE_PREFIXES = ('data/fe/source/images/skatepark/',)


def with_lowercase_folders(extract):
    """The reference's export names some screens' folders in lowercase (`hudcomponents`); the disc spells them its own way
    (`hudComponents`), which only Windows takes for the same. Adds the lowercase names to an extracted cache."""
    def wrapped(game, cache_root, *args, **kwargs):
        result = extract(game, cache_root, *args, **kwargs)
        root = Path(cache_root) / 'raw/data/fe/source/screens'
        for folder in list(root.iterdir()) if root.is_dir() else []:
            lower = folder.with_name(folder.name.lower())
            if folder.is_dir() and not lower.exists():
                lower.symlink_to(folder.name, target_is_directory=True)
        return result
    return wrapped


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--game', type=Path, required=True, help='the extracted disc')
    parser.add_argument('--assets', type=Path, required=True, help='the prepared install\'s assets folder')
    parser.add_argument('--work', type=Path, default=Path(__file__).resolve().parent.parent.parent / 'game_data' / 'menu-movies-work',
                        help='a work folder (extraction cache)')
    parser.add_argument('--dlc', type=Path, help='the DLC packages folder (default: `dlc` next to the disc): their replay editor, map '
                        'pictures and texts join the disc\'s')
    parser.add_argument('--reference', type=Path,
                        default=Path(__file__).resolve().parent.parent.parent / 'skate-3-rust-engine',
                        help='the skate-3-rust-engine checkout (default: next to this repo)')
    args = parser.parse_args()
    sys.path[:0] = [str(args.reference.resolve() / 'tools'), str(args.reference.resolve())]
    import prepare_menu_movies as menus  # noqa: E402  (the reference's export)
    # Park Setup's thumbnails, loaded by name (`fe\source\images\skatepark\<thumb>`, retail 825B4638): in fedynamic.big
    # with the map pictures.
    menus.IMAGE_PREFIXES_DYNAMIC = tuple(dict.fromkeys(menus.IMAGE_PREFIXES_DYNAMIC + VITA_IMAGE_PREFIXES))

    assets = args.assets.resolve()
    collections = assets / 'private/stock/skater-collections.json'
    # The screens already installed stay (a newer reference checkout may list fewer roots): an export only adds.
    installed = assets / 'private/menu-movies/manifest.json'
    kept = []
    if installed.is_file():
        import json
        kept = [k for k in json.loads(installed.read_text()).get('movies', {}) if k.startswith('source/screens/')]
    roots = tuple(dict.fromkeys(list(menus.MENU_ROOTS) + kept + list(VITA_ROOTS)))
    menus.extract_project = with_lowercase_folders(menus.extract_project)
    manifest = menus.prepare(args.game.resolve(), args.work.resolve(), collections, roots=roots, dlc=dlc_folder(args.game, args.dlc))
    if manifest.get('missing_movies'):
        print(f"prepare_menu_screens: not on the disc: {', '.join(manifest['missing_movies'])}")
    missing = [r for r in VITA_ROOTS if menus.library_key(r) not in manifest['movies']]
    if missing:
        sys.exit(f'prepare_menu_screens: no movie for {missing}')
    menus.install(assets, args.work.resolve() / 'runtime')
    print(f"menu-movies: {len(manifest['movies'])} movies installed in {assets / 'private/menu-movies'}")


if __name__ == '__main__':
    main()
