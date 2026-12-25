#!/usr/bin/env python3
"""The career start chain's rows, for `vita-bake career` (Phase 5 CS, owner decision 7 Dec 2026).

Upstream setup (PR #68) leaves out the rows of the start chain's park challenges. tut_skpk_01..05 fail with "no
district for the row world": their row world (ClassRefSpec_world) is `dist_startpark_tutorialsignup`. film_univ_09
and film_skpk_univ_01 (world `dist_startpark_progression`) fail with "no hull". Those two park worlds are the StartPark
under a park layout of the same name (setup's park-layouts/startpark_*.json), and their locators are the StartPark's
(data/content/global_locators/PARK/DIST_StartPark).

Their mission hulls are filed under the chain's internal names (`tut_univ_01`, `tut_skpk_univ_01`, `tut_park_0N`).

This runs upstream's own `challenges.export` with patches in memory (the checkout is not touched, no bytecode is
written): the tutorial and film builders find the hull by its internal name and map the two park worlds to
`dist_startpark`, and each such row gets `park_layout`, the layout it runs under. Only rows that upstream's export does not already hold are kept.

    tools/career_start_rows.py --game ../game_data/skate3_x360 --assets <install>/assets [--reference <the pinned checkout>]
                               [--work ../game_data/career-start-work]

writes ASSETS/private/career-start.json: {"format", "version", "tutorials": [row], "films": [row + "dmos"], "categories":
{challenge id: its map family}, "teleports": {locator: its matrix, for each one the career's graphs send the player to}}. Data from the user's own game: never
commit it.
"""
import argparse
import json
import sys
import types
from pathlib import Path

sys.dont_write_bytecode = True
FORMAT = "skate-vita.career-start"
VERSION = 3  # 2: films carry their hull's DMOs, EEntityType values are numbers; 3: the places the career's graphs send the player to
# The park worlds of the start chain: the district whose locators they use, the park layout they run under.
PARK_WORLDS = {
    "dist_startpark_tutorialsignup": ("dist_startpark", "startpark_tutorialsignup"),
    "dist_startpark_progression": ("dist_startpark", "startpark_progression"),
}
# Their mission hulls (missions.big data/content/missions/<hull>/) are filed under the chain's internal names, not the ids.
HULLS = {
    "film_univ_09": "tut_univ_01",
    "film_skpk_univ_01": "tut_skpk_univ_01",
    **{f"tut_skpk_0{n}": f"tut_park_0{n}" for n in range(1, 6)},
}
# ObjectiveContextual.EEntityType in retail's registration order (82C6A9E0 pushes each name with its index as the
# value): upstream's translator leaves the enum as "enum", which the bake makes an error when reached.
ENTITY_TYPES = ("MaleTeen FemaleTeen FemaleAdult MaleAdult BusinessMan BusinessWoman FemaleSkater MaleSkater FemaleTourist "
                "MaleTourist Granny SecurityGuard Bum Jock Pro Skater Car SportsCar MuscleCar SUV Truck Barrier Bench Box Chair "
                "Dumpster GarbageBin Keg Mailbox ManniePad NewspaperBox OilDrum Planter Pylon QuarterPipe Rail Ramp Table "
                "VendingMachine Staircase Shopping Awning BikeRack BillBoard Bollard Boulder BusShelter CableCar CargoContainer "
                "ElectricalBox Fence FireHydrant FlagPole HydroLine HydroPole LampPole PhoneBooth Sign").split() + [
                    f"DLC{n:03}" for n in range(1, 21)]


# The objects a mission script spawns (cSim_Global.xsf, tutorials/oncommand_spawndmos: Dmo.Spawn(type, locator), kept
# as the world scripting object's dmoHandle1..3 and unspawned by oncommand_removedmos). Only tut_park_02's hull has such
# a script. The barrier's locator is spelled with two underscores in the hull, one in the script. The templates are the
# `pylon_dmo` and `construction_barrier_dmo` vault records.
SCRIPT_DMOS = {
    "tut_skpk_02": [("Pylon_DMO_1003", "0000AA6403E38707"), ("Pylon_DMO_1004", "0000AA6403E38707"),
                    ("Construction_Barrier__DMO_1002", "00017FB203E38707")],
}


def script_dmos(work: Path, key: str):
    """SCRIPT_DMOS with each object's place read from the hull's locators; the GUID is the dmoHandle number."""
    from asset_pipeline import map_starts, map_volumes
    wanted = SCRIPT_DMOS.get(key, [])
    if not wanted:
        return []
    places = {}
    for _, _, arena in map_volumes.stream_arenas(work / "hulls" / "data/content/missions" / HULLS[key]):
        places.update({r["locator"]: r["matrix"] for r in map_starts.location_records(arena)})
    missing = [name for name, _ in wanted if name not in places]
    if missing:
        raise SystemExit(f"{key}: no locator {missing} in the hull")
    return [{"name": name, "guid": "%016X" % n, "template": template, "matrix": places[name], "entity_type": None}
            for n, (name, template) in enumerate(wanted, 1)]


def known_enums(node):
    """The objective programs with each ObjectiveContextual.EEntityType value as its number."""
    if isinstance(node, list):
        return [known_enums(n) for n in node]
    if not isinstance(node, dict):
        return node
    name = node.get("enum")
    if isinstance(name, str) and name.startswith("ObjectiveContextual.EEntityType.") and len(node) == 1:
        return {"lit": float(ENTITY_TYPES.index(name.rsplit(".", 1)[1]))}
    return {k: known_enums(v) for k, v in node.items()}


def hull_dmos(work: Path, hull: str):
    """The movable objects (DMO locators) the mission hull streams in: the objects its objectives watch by GUID."""
    from asset_pipeline import dynamic_props, map_volumes
    folder = work / "hulls" / "data/content/missions" / hull
    if not folder.is_dir():
        return []
    rows = []
    for _, _, arena in map_volumes.stream_arenas(folder):
        for d in dynamic_props.locators(arena):
            name = d["name"].split("_0x")[0]
            # Its EEntityType (DMOs.IsOverDMO) from the name (DMO_UN_DumpsterClosed: Dumpster). NOT RETAIL: retail's
            # per-type value is not read; the longest type name the locator name holds.
            kinds = [t for t in ENTITY_TYPES if t.lower() in name.lower()]
            kind = ENTITY_TYPES.index(max(kinds, key=len)) if kinds else None
            rows.append({"name": name, "guid": d["instance_id"], "template": d["template_id"], "matrix": d["matrix"], "entity_type": kind})
    return rows


def patched_module(reference: Path):
    path = reference / "tools/asset_pipeline/challenges.py"
    source = path.read_text(encoding="utf-8")
    edits = [
        # A completion rule inherited from a parent row (Darkslides' and Underflips' hidden steps take their tutorial's
        # row): upstream reads only the row's own field and exports an empty rule, which completes at once.
        ("                 'condition': translate(lua_text(binary, fields.get(DEFINITION)))}\n",
         "                 'condition': translate(lua_text(binary, fields.get(DEFINITION)))}\n"
         "        found = None if fields.get(DEFINITION) else inherited_field(rows_by_hash, objective, DEFINITION)\n"
         "        if found:\n"
         "            source = (binary_of or (lambda _row: None))(found[1]) or binary\n"
         "            entry['condition'] = translate(lua_text(source, found[0]))\n"),
        # the tutorial builder: a park world reads the StartPark's locators and records its layout
        ("        district = next((d for d, _ in global_locators() if hash64(d) == world), None)\n"
         "        if district is None:\n"
         "            raise ValueError('no district for the row world')\n",
         "        district = next((d for d, _ in global_locators() if hash64(d) == world), None)\n"
         "        park = next((p for n, p in PARK_WORLDS.items() if hash64(n) == world), None)\n"
         "        if district is None and park:\n"
         "            district = park[0]\n"
         "        if district is None:\n"
         "            raise ValueError('no district for the row world')\n"),
        ("            id=key, family=TUTORIAL, map=label_of(district), district=district,\n",
         "            id=key, family=TUTORIAL, map=label_of(district), district=district,\n"
         "            park_layout=park[1] if park else None,\n"),
        # the tutorial builder's hull: the chain's internal name
        ("        folder = work / 'hulls' / MISSIONS / key\n"
         "        if key in hulls and not folder.is_dir():\n"
         "            hulls[key][0].extract_entries(hulls[key][1], work / 'hulls')\n",
         "        folder = work / 'hulls' / MISSIONS / HULLS.get(key, key)\n"
         "        if HULLS.get(key, key) in hulls and not folder.is_dir():\n"
         "            hulls[HULLS.get(key, key)][0].extract_entries(hulls[HULLS.get(key, key)][1], work / 'hulls')\n"),
        # the film builder: the hull by the chain's internal name, the park world's district and layout
        ("        hull = key if key in hulls or not key.endswith('_sp') else key[:-3]\n",
         "        hull = HULLS.get(key) or (key if key in hulls or not key.endswith('_sp') else key[:-3])\n"),
        ("        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)\n"
         "        district = next((d for d, _ in global_locators() if hash64(d) == world), None)\n"
         "\n"
         "        def raw(name):\n",
         "        world = int((fields.get(WORLD) or {}).get('data', '0' * 16)[:16], 16)\n"
         "        district = next((d for d, _ in global_locators() if hash64(d) == world), None)\n"
         "        park = next((p for n, p in PARK_WORLDS.items() if hash64(n) == world), None)\n"
         "        if district is None and park:\n"
         "            district = park[0]\n"
         "\n"
         "        def raw(name):\n"),
        ("            id=key, family=family, map=label_of(district) if district else None, district=district,\n",
         "            id=key, family=family, map=label_of(district) if district else None, district=district,\n"
         "            park_layout=park[1] if park else None,\n"),
        # the film builder's objective volumes: any volume id among a call's arguments (DMOs.IsDMOInVolume(tester, id,
        # name), Terrain.IsInVolume(item, id)), named by the next argument when it is a "DIST_x|name" text, else by its id
        ("                if 'Volume' in str(node.get('api', '')) and len(args) >= 2:\n"
         "                    instance, name = args[0].get('lit') if isinstance(args[0], dict) else None, args[1].get('lit') if isinstance(args[1], dict) else None\n"
         "                    if isinstance(instance, str) and instance.isdigit() and isinstance(name, str) and folder is not None:\n",
         "                lits = [a.get('lit') if isinstance(a, dict) else None for a in args] + [None]\n"
         "                pairs = [(lits[i], lits[i + 1] if isinstance(lits[i + 1], str) and '|' in lits[i + 1] else '%016x' % int(lits[i]))\n"
         "                         for i in range(len(args)) if isinstance(lits[i], str) and lits[i].isdigit()] if 'Volume' in str(node.get('api', '')) else []\n"
         "                for instance, name in pairs:\n"
         "                    if folder is not None:\n"),
        # the tutorial builder's objective volumes (the park lessons): every id among the objectives' literals that is a volume
        # of the hull (the programs keep them in variables: `var ramp1TargetVolume = "3202..."`), named by its id
        ("        objectives = objective_rows(rows_by_hash, refs(fields.get(OBJECTIVES)), bank_binary, binary_of)\n"
         "        return dict(\n",
         "        objectives = objective_rows(rows_by_hash, refs(fields.get(OBJECTIVES)), bank_binary, binary_of)\n"
         "        lesson_volumes = {}\n"
         "        lesson_locators = {}\n"
         "\n"
         "        def walk_lits(node):\n"
         "            if isinstance(node, dict):\n"
         "                lit = node.get('lit')\n"
         "                if isinstance(lit, str) and lit.isdigit() and len(lit) >= 15 and folder.is_dir():\n"
         "                    shape = volume_of(folder, int(lit))\n"
         "                    if shape:\n"
         "                        lesson_volumes['%016x' % int(lit)] = dict(name='%016x' % int(lit), id='%016x' % int(lit), volume=shape)\n"
         "                elif isinstance(lit, str) and lit.startswith('tut_park') and lit not in lesson_locators:\n"
         "                    try:\n"
         "                        lesson_locators[lit] = place(lit)['matrix']\n"
         "                    except ValueError as e:\n"
         "                        print(f'challenges: {key} locator {e}', file=sys.stderr)\n"
         "                for v in node.values():\n"
         "                    walk_lits(v)\n"
         "            elif isinstance(node, list):\n"
         "                for v in node:\n"
         "                    walk_lits(v)\n"
         "        walk_lits(objectives)\n"
         "        return dict(\n"
         "            objective_volumes=sorted(lesson_volumes.values(), key=lambda v: v['name']),\n"),
        # the map's items: each challenge's family (`map_category`), whose members the Challenge Map shows together
        ("                          icon=icon_of(fields)))\n",
         "                          icon=icon_of(fields),\n"
         "                          category=((fields.get('map_category') or fields.get('Hash_50D9293B818507EC') or {}).get('data') or '')[:16]))\n"),
        ("            locators=teleport_locators(key, (presentation, objectives), place))\n",
         "            locators={**teleport_locators(key, (presentation, objectives), place), **lesson_locators})\n"),
    ]
    for old, new in edits:
        if source.count(old) != 1:
            raise SystemExit(f"upstream challenges.py changed: `{old[:60]}` found {source.count(old)} times")
        source = source.replace(old, new)
    module = types.ModuleType("asset_pipeline.challenges")
    module.__package__ = "asset_pipeline"
    module.__file__ = str(path)
    module.PARK_WORLDS = PARK_WORLDS
    module.HULLS = HULLS
    sys.modules["asset_pipeline.challenges"] = module
    exec(compile(source, str(path), "exec"), module.__dict__)
    return module


def graph_teleports(game: Path, progression: dict):
    """The locators the career's graphs send the player to (their Teleport calls and TeleportLocalPlayer events), with
    their matrices from the disc's global locators (data/content/global_locators/*/DIST_<district>/*.rx2)."""
    from asset_pipeline import map_starts
    wanted = {}

    def walk(node):
        if isinstance(node, list):
            for v in node:
                walk(v)
        elif isinstance(node, dict):
            if node.get("type") == "TeleportLocalPlayer" and node["args"][0]:
                wanted[node["args"][0]] = node["args"][1]
            if node.get("op") == "teleport" and node.get("locator"):
                wanted[node["locator"]] = node.get("district")
            for v in node.values():
                walk(v)

    walk(progression.get("graphs"))
    folders = {f.name.lower(): f for f in (game / "data/content/global_locators").glob("*/*") if f.is_dir()}
    places, missing = {}, []
    for locator, district in sorted(wanted.items()):
        folder = folders.get(PARK_WORLDS.get(district, (district,))[0])
        rows = [r for f in sorted(folder.glob("*.rx2")) for r in map_starts.location_records(f.read_bytes())] if folder else []
        matrix = next((r["matrix"] for r in rows if r["locator"].lower() == locator.lower()), None)
        if matrix is None:
            missing.append(f"{locator} ({district})")
        else:
            places[locator] = matrix
    print(f"graph teleports: {len(places)} places; not on the disc: {', '.join(missing) or 'none'}")
    return places


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "career-start-work")
    a = ap.parse_args()
    reference = a.reference.resolve()
    sys.path[:0] = [str(reference / "tools"), str(reference), str(reference / "tools/vendor/university/tools/vanilla_map_extraction/tools")]
    import asset_pipeline  # noqa: F401  (the package; challenges is replaced below)
    module = patched_module(reference)
    out = a.work / "challenges.json"
    a.work.mkdir(parents=True, exist_ok=True)
    reports = []
    module.export(a.game.resolve(), {}, [], a.work, out, None, reports.append)
    doc = json.loads(out.read_text(encoding="utf-8"))
    base = json.loads((a.assets / "private" / "challenges.json").read_text(encoding="utf-8"))
    out_doc = {"format": FORMAT, "version": VERSION}
    for family in ("tutorials", "films"):
        # (From pin 3a099ce9 on, upstream's export has film_univ_09 too, but with no map, place or layout: it cannot start.)
        known = {r["id"] for r in base.get(family, []) if r.get("map")}
        out_doc[family] = [known_enums(r) for r in doc.get(family, []) if r["id"] not in known and r["id"] in HULLS]
    for row in out_doc["films"] + out_doc["tutorials"]:
        row["dmos"] = hull_dmos(a.work, HULLS[row["id"]]) + script_dmos(a.work, row["id"])
    # The tutorials' objectives whose rule setup exported empty, with the inherited rule.
    empty = {o["key"] for r in base.get("tutorials", []) for o in r["objectives"] if not o["condition"].get("body")}
    out_doc["conditions"] = {o["key"]: known_enums(o["condition"]) for r in doc.get("tutorials", []) for o in r["objectives"]
                             if o["key"] in empty and o["condition"].get("body")}
    print(f"inherited rules: {', '.join(sorted(out_doc['conditions'])) or 'none'}; still empty: {', '.join(sorted(empty - set(out_doc['conditions']))) or 'none'}")
    out_doc["categories"] = {i["id"]: i["category"] for i in doc.get("map_items", []) if i.get("pool") and i.get("category")}
    print(f"challenge families: {len(out_doc['categories'])} challenges, {len(set(out_doc['categories'].values()))} families")
    progression = a.assets / "private" / "progression.json"
    out_doc["teleports"] = graph_teleports(a.game.resolve(), json.loads(progression.read_text(encoding="utf-8"))) if progression.is_file() else {}
    target = a.assets / "private" / "career-start.json"
    target.write_text(json.dumps(out_doc), encoding="utf-8")
    print(f"wrote {target}: " + "; ".join(f"{f}: {', '.join(r['id'] for r in out_doc[f])}" for f in ("tutorials", "films")))
    for row in out_doc["films"] + out_doc["tutorials"]:
        print(f"  {row['id']}: {len(row['dmos'])} hull DMOs " + ", ".join(f"{d['name']} {d['guid']} type {d['entity_type']}" for d in row["dmos"]))
    for line in reports:
        if "left out" in line:
            print("still left out:", ", ".join(p.strip() for p in line.split("left out:")[1].split(",") if "skpk" in p or "univ_09" in p))
    return 0


if __name__ == "__main__":
    sys.exit(main())
