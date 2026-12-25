#!/usr/bin/env python3
"""Adds the DLC packages' clothes to the character customiser's library (Phase 5 CD).

Upstream's customiser setup reads one archive, `data/content/createacharacter.big`, and its catalog
`cas_db_xfd1ca62f_000.xml`. Each DLC package's BIG holds the same kind of files (models, textures, thumbnails) and its own
full catalog XML (the disc's plus the pack's items). This script
  * merges the disc's catalog with the items every DLC catalog adds (the `mat` rows and each `comp`'s `mod` rows),
  * runs the reference's catalog, library and lighting stages with an archive that is the disc's BIG and the DLC BIGs
    together (the reference's modules are used as they are; only the archive class they open is swapped), on a copy of
    the install's current customiser set (hard links: the models and textures already made are reused),
  * points `current.json` at the new set (the old pointer stays as `current.json.pre-dlc`).
`vita-bake cas` reads the result as before. The output is copyrighted data from the user's own disc and packages: it stays
in the private prepared folder.

    tools/cas_dlc.py --game ../game_data/skate3_x360 --assets $INSTALL/assets [--dlc <the DLC packages folder>]

Without DLC packages it changes nothing.
"""
import argparse
import dataclasses
import json
import shutil
import sys
import uuid
import xml.etree.ElementTree as ET
from pathlib import Path

sys.dont_write_bytecode = True
from player_inputs import dlc_bigs, dlc_folder  # noqa: E402

CATALOG = 'data/content/recipe/createacharacter/cas_db_xfd1ca62f_000.xml'
RECIPES = 'data/content/recipe/createacharacter/'


def merge_catalogs(base, extras):
    """The disc's catalog XML plus the rows each extra catalog adds: (xml bytes, counts)."""
    root = ET.fromstring(base)
    mats = {m.get('id') for m in root.findall('mat')}
    comps = {c.get('n'): c for c in root.findall('comp')}
    added = {'mat': 0, 'mod': 0, 'variant': 0}
    for extra in extras:
        other = ET.fromstring(extra)
        for mat in other.findall('mat'):
            if mat.get('id') not in mats:
                root.append(mat)
                mats.add(mat.get('id'))
                added['mat'] += 1
        for comp in other.findall('comp'):
            mine = comps.get(comp.get('n'))
            if mine is None:
                root.append(comp)
                comps[comp.get('n')] = comp
                added['mod'] += len(comp)
                continue
            have = {m.get('id'): m for m in mine}
            for mod in comp:
                known = have.get(mod.get('id'))
                if known is None:
                    mine.append(mod)
                    have[mod.get('id')] = mod
                    added['mod'] += 1
                    continue
                # A model the disc has: the pack adds material variants to its lods (one `matinst` per lod).
                for lod in mod.findall('lod'):
                    mine_lod = next((l for l in known.findall('lod') if l.get('idx') == lod.get('idx')), None)
                    if mine_lod is None:
                        continue
                    for inst, mine_inst in zip(lod.findall('matinst'), mine_lod.findall('matinst')):
                        ids = {v.get('id') for v in mine_inst}
                        for var in inst:
                            if var.get('id') not in ids:
                                mine_inst.append(var)
                                ids.add(var.get('id'))
                                added['variant'] += 1
    return b'<?xml version="1.0" standalone="yes" ?>\n' + ET.tostring(root), added


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--game', type=Path, required=True, help='the extracted disc')
    parser.add_argument('--assets', type=Path, required=True, help="the prepared install's assets folder")
    parser.add_argument('--dlc', type=Path, help='the folder with the DLC packages (default: `dlc` next to the disc)')
    parser.add_argument('--reference', type=Path, default=Path(__file__).resolve().parent.parent.parent / 'skate-3-rust-engine')
    parser.add_argument('--work', type=Path, default=Path(__file__).resolve().parent.parent.parent / 'game_data' / 'cas-dlc-work')
    args = parser.parse_args()
    dlc = dlc_folder(args.game, args.dlc)
    if dlc is None:
        print('cas_dlc: no DLC packages, nothing to add')
        return
    sys.path.insert(0, str(args.reference.resolve()))
    from tools.owned_game.big import BigArchive

    game, assets = args.game.resolve(), args.assets.resolve()
    base_big = game / 'data/content/createacharacter.big'
    base = BigArchive(base_big)
    base_entries = {e.path.lower(): e for e in base.entries}
    extras, archives = [], []
    for path in dlc_bigs(args.reference.resolve(), dlc, args.work.resolve()):
        archive = BigArchive(path)
        names = {e.path: e for e in archive.entries}
        catalogs = [n for n in names if n.startswith(RECIPES) and n.endswith('.xml')]
        for n in catalogs:
            extras.append(archive.read(names[n]))
        archives.append(archive)  # every package's files (a pack's items may use another pack's textures)
        print(f'cas_dlc: {path.name}: {len(archive.entries)} entries, catalog {catalogs}')
    merged, added = merge_catalogs(base.read(base_entries[CATALOG.lower()]), extras)
    print(f'cas_dlc: the DLC catalogs add {added["mat"]} materials, {added["mod"]} models and {added["variant"]} material variants')

    # One archive for the disc's BIG and the DLC BIGs; the catalog read gives the merged XML.
    @dataclasses.dataclass
    class Entry:
        index: int
        path: str
        offset: int
        stored_size: int
        unpacked_size: int
        compression: int
        owner: object = None

    class Overlay:
        def __init__(self, path):
            self.path = Path(path)
            self.entries = []
            seen = set()
            for archive in [base] + archives:
                for e in archive.entries:
                    key = e.path.lower()
                    if key in seen or (archive is not base and key.startswith(RECIPES) and not key.endswith('.xml')):
                        continue
                    if key.startswith(RECIPES) and archive is not base:
                        continue  # each DLC's own catalog is merged, not listed
                    seen.add(key)
                    self.entries.append(Entry(len(self.entries), e.path, e.offset, e.stored_size, e.unpacked_size, e.compression, archive))

        def read(self, entry):
            if entry.path.lower() == CATALOG.lower():
                return merged
            owner = getattr(entry, 'owner', None) or base
            return owner.read(next(e for e in owner.entries if e.path == entry.path))


    def opener(path):
        return Overlay(path) if Path(path).name == 'createacharacter.big' else BigArchive(path)

    from tools.asset_pipeline import customisation_catalog, customisation_library, customiser_lighting
    for module in (customisation_catalog, customisation_library, customiser_lighting):
        module.BigArchive = opener

    # The new set: a hard-linked copy of the current one, its catalog and library outputs cleared.
    custom = assets / 'private/customisation'
    current = json.loads((custom / 'current.json').read_text())
    old = custom / 'sets' / current['set']
    identity = uuid.uuid4().hex
    new = custom / 'sets' / identity
    shutil.copytree(old, new, copy_function=lambda s, d: __import__('os').link(s, d))
    for name in ('catalog.json', 'native.json', 'library-base.json', 'library-v3.json', 'library.json'):
        (new / name).unlink(missing_ok=True)
    shutil.rmtree(new / 'database', ignore_errors=True)
    shutil.rmtree(new / 'source/data/content/recipe', ignore_errors=True)

    customisation_catalog.prepare(game, new)
    data = customisation_library.prepare(dict(assets=str(assets), game_root=str(game), directory=str(new),
                                              library_index='library-base.json', workers=1))
    print(f'cas_dlc: library {len(data["models"])} models, {len(data["materials"])} materials, {len(data["errors"])} errors')
    customiser_lighting.prepare(game, assets, new, json.loads((new / 'library-base.json').read_text()))

    shutil.copy2(custom / 'current.json', custom / 'current.json.pre-dlc')
    current['set'] = identity
    (custom / 'current.json').write_text(json.dumps(current))
    print(f'cas_dlc: set {identity} is current (the old one: {old.name})')


if __name__ == '__main__':
    main()
