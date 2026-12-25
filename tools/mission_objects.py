#!/usr/bin/env python3
"""The objects a challenge brings into the world while it runs, for `vita-bake career` and `vita-bake catalog`.

Retail streams the mission hulls a challenge requires (`data/content/missions/<hull>/` of missions.big: the bank row's
RequiredChallengeHull list, the row's own name when it is empty, 82DD52F0; a contest round's RequiredChallengeHulls,
loaded by contest_shared's round setup). A hull holds

- movable objects (DMO locators): ramps, benches, the dumpster Flat Blaster is about;
- static scenery (its presentation arena, with the collision and the rails of its simulation arena): the truck Flat
  Blaster rides, the cars of a photo challenge, the stands of a contest.

    tools/mission_objects.py --game ../game_data/skate3_x360 --assets <install>/assets \
        --catalog <the object catalogue's install>/assets --reference <the pinned upstream checkout> [--work DIR] [--contests]

writes ASSETS/private/mission-objects.json: {"format", "version", "hulls": {hull: {"dmos": [...], "scenery": template}},
"challenges": {row id: {"hulls": [hull], "rounds": [[hull]]}}}, and CATALOG/private/object-catalog/scenery.skate / .json,
the scenery as static pieces in world space (one per hull, the template id the hull's hash). `--contests` exports the
contests' scenery too (stands and banners: 0.3 to 1.4 MB of mesh and about 3 MB of textures each).

The output is data from the user's own game: never commit it.
"""
import argparse
import hashlib
import json
import re
import struct
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
FORMAT = "skate-vita.mission-objects"
VERSION = 1
FAMILIES = ("challenges", "tutorials", "races", "contests", "follow_the_leaders", "films", "photos", "hall_of_meats", "one_ups")
BANK_CLASS = "Hash_A4F35B159D7432B5"
ROUND_HULLS = "Hash_6266AB67D97AC208"  # RequiredChallengeHulls


def scenery_id(hull: str) -> str:
    return hashlib.sha256(f"mission-scenery#{hull}".encode()).hexdigest()[:16].upper()


def hull_names(field, binary: bytes) -> list:
    """A list of string pointers (RequiredChallengeHull / RequiredChallengeHulls)."""
    out = []
    for item in ((field or {}).get("array") or {}).get("items") or []:
        at = struct.unpack_from(">I", bytes.fromhex(item), 0)[0]
        name = binary[at:binary.index(0, at)].decode("latin1").casefold() if at else ""
        if name:
            out.append(name)
    return out


def required(reference: Path, game: Path, work: Path, rounds_of: dict) -> tuple:
    """({challenge id: [hull]} of the bank rows, {contest id: [[hull] per round]})."""
    from asset_pipeline.challenges import BANKS, REQUIRED_HULL
    from asset_pipeline.environment import key_hash
    from asset_pipeline.teleporters import _sources
    from asset_pipeline.vlt import convert

    names = (reference / "tools/asset_pipeline/names.txt").read_text(encoding="utf-8").splitlines()
    disc = next(a for _, a in _sources(game, ()))
    schema = work / "schema"
    if not (schema / "data/db/skaterschema.vlt").is_file():
        disc.extract_entries([e for e in disc.entries if Path(e.path).name.lower() in {"skaterschema.bin", "skaterschema.vlt"}], schema)
    base, rounds = {}, {}
    folder = work / "vaults"
    folder.mkdir(parents=True, exist_ok=True)

    def vault(archive, entries, stem):
        out = folder / Path(stem).name
        for suffix in (".vlt", ".bin"):
            out.with_suffix(suffix).write_bytes(archive.read(entries[stem + suffix]))
        return convert(schema / "data/db/skaterschema", out, names)["collections"], out.with_suffix(".bin").read_bytes()

    for _, archive in _sources(game, ()):
        entries = {e.path.replace("\\", "/").lower(): e for e in archive.entries}
        for stem in [p[:-4] for p in entries if p.startswith(BANKS) and p.endswith(".vlt") and p[:-4] + ".bin" in entries]:
            rows, binary = vault(archive, entries, stem)
            for row in rows:
                if row["class"] == BANK_CLASS:
                    found = hull_names(row["fields"].get(REQUIRED_HULL), binary)
                    if found:
                        base.setdefault(row["key"].casefold(), found)
        for key, wanted in rounds_of.items():
            stem = f"data/db/challenge_local_data/{key}"
            if key in rounds or stem + ".vlt" not in entries:
                continue
            rows, binary = vault(archive, entries, stem)
            of_row = {key_hash(row["key"]): hull_names(row["fields"].get(ROUND_HULLS), binary) for row in rows}
            rounds[key] = [of_row.get(int(k, 16), []) for k in wanted]
    return base, rounds


class HullSource:
    """A hull's presentation arenas as park_layout.piece_template reads a park piece's: its model and its textures by
    the id in their arena's name."""

    def __init__(self, hull: str, arenas: list):
        self.models, self.textures, self.static, self.dynamic = {}, {}, {}, {}
        for raw in arenas:
            found = re.search(rb"0x([0-9a-fA-F]{16})\.Texture", raw)
            if found:
                self.textures[int(found[1], 16)] = raw
            else:
                self.models[hull] = raw
                self.static[hull] = dict(arena=hull)

    def read(self, table, key):
        return table[key]


def scenery(hull: str, folder: Path, work: Path):
    """(template, textures) of a hull's static scenery, None when it has none: the presentation arena's meshes, with the
    collision and the rails of the simulation arena's placed part (both in world space)."""
    import numpy as np
    from asset_pipeline.dynamic_props import decode_grind_splines, records, sections, template_collision
    from asset_pipeline.map_volumes import stream_arenas
    from asset_pipeline.park_layout import piece_template

    if not any(folder.glob("*_Pres.xst")):
        return None
    source = HullSource(hull, [raw for _, _, raw in stream_arenas(folder, "Pres", "cPres_")])
    model = source.models.get(hull)
    if model is None or not any(s[5] == 0xEB0023 for s in sections(model)):
        return None
    found = piece_template(source, hull, work)
    if found is None:
        return None
    template, textures = found
    # Two hulls (hom_univ_06, race_univ_04) hold only an exporter's placeholder triangle.
    if all(m["name"].startswith("placeholderGeo") for m in template["meshes"]):
        return None
    shapes, rails = [], []
    for _, _, raw in stream_arenas(folder):
        table = sections(raw)
        for _, at, _ in records(raw, 0xEB000D, 160):
            frame = np.array(struct.unpack_from(">16f", raw, at)).reshape(4, 4)
            shape = template_collision(raw, table, at)
            if shape:
                if not np.allclose(frame, np.eye(4), atol=1e-4):
                    raise ValueError(f"{hull}: placed scenery collision")
                shapes.append(shape)
        if any(s[5] == 0xEB0004 for s in table):
            rails += decode_grind_splines(raw)
    if len(shapes) > 1:
        raise ValueError(f"{hull}: {len(shapes)} collision parts")
    template.update(collision=shapes[0] if shapes else None, grind_splines=rails, grab_splines=[], characteristics=None, attach=None)
    return template, textures


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--assets", required=True, type=Path, help="the install the career is baked from, <install>/assets")
    ap.add_argument("--catalog", type=Path, help="the install the object catalogue is baked from (default: --assets)")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "mission-objects-work")
    ap.add_argument("--contests", action="store_true", help="the contests' scenery too")
    a = ap.parse_args()
    reference, game = a.reference.resolve(), a.game.resolve()
    sys.path[:0] = [str(reference / "tools"), str(reference),
                    str(reference / "tools/vendor/university/tools/vanilla_map_extraction/tools")]
    from asset_pipeline.dynamic_props import locators, write_placements
    from asset_pipeline.map_volumes import stream_arenas
    from owned_game.big import BigArchive

    private = a.assets / "private"
    doc = json.loads((private / "challenges.json").read_text(encoding="utf-8"))
    # The start chain's rows (tools/career_start_rows.py) carry their own objects.
    start = private / "career-start.json"
    chain = {r["id"] for rows in json.loads(start.read_text(encoding="utf-8")).values() if isinstance(rows, list) for r in rows} if start.is_file() else set()
    rows = [(f, r) for f in FAMILIES for r in doc.get(f, []) if r["id"] not in chain]
    otl = private / "otl-activities.json"
    if otl.is_file():
        rows += [("otl_activities", r) for r in json.loads(otl.read_text(encoding="utf-8")).get("otl_activities", [])]
    a.work.mkdir(parents=True, exist_ok=True)
    base, rounds = required(reference, game, a.work, {r["id"].casefold(): [x["key"] for x in r["rounds"]] for f, r in rows if f == "contests"})

    archive = BigArchive(next(game.rglob("missions.big")))
    files = {}
    for e in archive.entries:
        parts = e.path.replace("\\", "/").split("/")
        if len(parts) > 4 and parts[:3] == ["data", "content", "missions"]:
            files.setdefault(parts[3].casefold(), []).append((parts[-1], e))

    challenges, wanted, look = {}, {}, set()
    for family, row in rows:
        key = row["id"].casefold()
        own = [h for h in base.get(key, [key]) if h in files]
        per_round = [[h for h in names if h in files and h not in own] for names in rounds.get(key, [])]
        missing = [h for h in base.get(key, []) + [h for r in rounds.get(key, []) for h in r] if h not in files]
        if missing:
            print(f"{row['id']}: no such hull: {', '.join(missing)}")
        if own or any(per_round):
            challenges[row["id"]] = dict(hulls=own, rounds=per_round if any(per_round) else [])
        for h in own + [h for r in per_round for h in r]:
            wanted.setdefault(h, family)
            if family != "contests" or a.contests:
                look.add(h)

    hulls, placements, templates, textures = {}, [], {}, {}
    catalogue = (a.catalog or a.assets) / "private/object-catalog/catalog.json"
    models = {i["template"] for i in json.loads(catalogue.read_text(encoding="utf-8"))["items"]}
    with tempfile.TemporaryDirectory(prefix="mission-objects-") as temporary:
        for hull in sorted(wanted):
            folder = a.work / "hulls" / hull
            folder.mkdir(parents=True, exist_ok=True)
            for name, e in files[hull]:
                if not (folder / name).is_file():
                    (folder / name).write_bytes(archive.read(e))
            dmos = {}
            for _, _, arena in stream_arenas(folder):
                for d in locators(arena):
                    # the island and dead objects' names repeat their hashes after "_0x"
                    dmos.setdefault(d["instance_id"], dict(name=d["name"].split("_0x")[0], guid=d["instance_id"], template=d["template_id"], matrix=d["matrix"]))
            # some records name a model the disc does not hold (three ids; retail shows nothing for them either)
            dead = [d for d in dmos.values() if d["template"] not in models]
            if dead:
                print(f"{hull}: no model on the disc for {len(dead)} of {len(dmos)}: {', '.join(sorted({d['name'].rsplit('_', 1)[0] for d in dead}))}")
            entry = dict(dmos=sorted((d for d in dmos.values() if d["template"] in models), key=lambda d: d["guid"]), scenery=None)
            if hull in look:
                work = Path(temporary) / hull
                work.mkdir()
                found = scenery(hull, folder, work)
                if found:
                    template, more = found
                    key = entry["scenery"] = scenery_id(hull)
                    templates[key] = template
                    textures.update(more)
                    placements.append(dict(instance_id=hashlib.sha256(f"mission-scenery-instance#{hull}".encode()).hexdigest()[:16].upper(),
                                           template_id=key, name=hull, matrix=[[1.0, 0, 0, 0], [0, 1.0, 0, 0], [0, 0, 1.0, 0], [0, 0, 0, 1.0]]))
                    shape = template["collision"]
                    print(f"{hull}: scenery {key}, {len(template['meshes'])} meshes, {len(shape['triangles']) if shape else 0} collision triangles, "
                          f"{len(template['grind_splines'])} rails, {len(more)} textures")
            if entry["dmos"] or entry["scenery"]:
                hulls[hull] = entry
        if placements:
            out = (a.catalog or a.assets) / "private/object-catalog"
            out.mkdir(parents=True, exist_ok=True)
            write_placements("mission-scenery", "", placements, templates, textures, out / "scenery.skate")
    for row in challenges.values():
        row["hulls"] = [h for h in row["hulls"] if h in hulls]
        row["rounds"] = [[h for h in r if h in hulls] for r in row["rounds"]]
    challenges = {k: v for k, v in challenges.items() if v["hulls"] or any(v["rounds"])}
    target = private / "mission-objects.json"
    target.write_text(json.dumps(dict(format=FORMAT, version=VERSION, hulls=hulls, challenges=challenges)), encoding="utf-8")
    print(f"wrote {target}: {len(challenges)} challenges, {len(hulls)} hulls, {sum(len(h['dmos']) for h in hulls.values())} objects, {len(placements)} sceneries")
    return 0


if __name__ == "__main__":
    sys.exit(main())
