#!/usr/bin/env python3
"""What setup's export leaves out of the tutorials, for `vita-bake career` (Phase 5 C11): the trigger volumes (gates,
hint areas) and the objectives' HUD targets.

Upstream setup (PR #68 `f850698f`) exports no volumes for the Skate School tutorials: their objectives name volumes
("DIST_SkateSchool|tut_sksc_01_gate_01") that are not among the map's trigger volumes. They are in each tutorial's
hull, `data/content/missions/<id>/cSim_Global.xsf` of `missions.big`. This tool reads them with setup's own volume
reader (imported read-only from the reference checkout, no bytecode written there):

    tools/tutorial_volumes.py --game ../game_data/skate3_x360 --assets <install>/assets \
        [--reference <the pinned upstream checkout>] [--work ../game_data/tutorial-volumes-work]

writes ASSETS/private/tutorial-volumes.json: {"format", "version", "tutorials": {id: [volume]}}, the volumes each row
names, and "targets": {objective key: n} for the objectives whose definition counts to n > 1 (field
Hash_2B245EC6D20A64AA, retail's "n/d" objective row, 82C726E8), and "finishers": the keys of the objectives whose
completion completes the whole list (field Hash_BC7D59ECBB20868D, 82C6E4B0: the finish line). "markers": per objective
the blue ribbons retail shows while it is armed or active (field Hash_7AE8FEF77A54BB91, 82C73FC8: arrows at the hull's
locators, the gates' authored shapes), and "splines": per tutorial those shapes. A name with no volume in its hull is reported. The
output is data from the user's own game: never commit it.
"""
import argparse
import json
import re
import struct
import sys
from pathlib import Path

sys.dont_write_bytecode = True
FORMAT = "skate-vita.tutorial-volumes"
VERSION = 1


def parse_marker(item: bytes, text) -> dict:
    """One tVisualEditorData entry (80 bytes; 82D4F720). Type 0: a `ribbon_indicator` row (+0x28) in a
    `ribbon_spline_colour` (+0x40) at the locator named at +0x18. Type 1: the authored spline with the id at +0x10."""
    kind = struct.unpack_from(">I", item, 0)[0]
    if kind == 0:
        return dict(locator=text(struct.unpack_from(">I", item, 0x18)[0]),
                    indicator=struct.unpack_from(">Q", item, 0x28)[0], colour=struct.unpack_from(">Q", item, 0x40)[0])
    if kind == 1:
        return dict(spline="%016X" % struct.unpack_from(">Q", item, 0x10)[0])
    raise ValueError(f"unknown marker type {kind}")


def objective_fields(reference: Path, game: Path, work: Path, wanted: set, icons: dict | None = None) -> tuple:
    """Of the wanted objective definitions (or a parent row): {key (casefolded): target} where the target is above 1,
    the keys whose completion completes the whole objective list, and {key: [marker]}."""
    from asset_pipeline.challenges import BANKS, SKATER_COLLECTIONS
    from asset_pipeline.teleporters import _sources
    from asset_pipeline.vlt import convert

    names = (reference / "tools/asset_pipeline/names.txt").read_text(encoding="utf-8").splitlines()
    disc = next(a for _, a in _sources(game, ()))
    schema = work / "schema"
    if not (schema / "data/db/skaterschema.vlt").is_file():
        disc.extract_entries([e for e in disc.entries if Path(e.path).name.lower() in {"skaterschema.bin", "skaterschema.vlt"}], schema)
    rows, binaries = {}, {}
    for _, archive in _sources(game, ()):
        entries = {e.path.replace("\\", "/").lower(): e for e in archive.entries}
        banks = [p[:-4] for p in entries if p.startswith(BANKS) and p.endswith(".vlt") and p[:-4] + ".bin" in entries]
        if SKATER_COLLECTIONS + ".vlt" in entries:
            banks.append(SKATER_COLLECTIONS)
        for bank in banks:
            stem = work / "banks" / Path(bank).name
            stem.parent.mkdir(parents=True, exist_ok=True)
            for suffix in (".vlt", ".bin"):
                stem.with_suffix(suffix).write_bytes(archive.read(entries[bank + suffix]))
            binary = stem.with_suffix(".bin").read_bytes()
            for row in convert(schema / "data/db/skaterschema", stem, names)["collections"]:
                if rows.setdefault((row["class"], row["key"].casefold()), row) is row:
                    binaries[id(row)] = binary
    def owner(cls, row, name):
        """(row, field) of the row of the parent chain that has the field."""
        seen = set()
        while row is not None and row["key"] not in seen:
            seen.add(row["key"])
            field = row["fields"].get(name)
            if field and field.get("data"):
                return row, field
            row = rows.get((cls, (row.get("parent") or "").casefold()))
        return None, {}

    def inherited(cls, row, name):
        return owner(cls, row, name)[1].get("data")

    # The free skate icon of each challenge (retail 82D53F70): its bank row's `ribbon_indicator` reference, inherited.
    for key in list(icons or ()):
        row = rows.get(("Hash_A4F35B159D7432B5", key))
        ref = inherited("Hash_A4F35B159D7432B5", row, "Hash_284B07325D587CC4") if row else None
        if ref and len(ref) >= 32 and int(ref[16:32], 16):
            icons[key] = "Hash_%s" % ref[16:32].upper()
    targets, finishers, markers = {}, set(), {}
    for (cls, key), row in rows.items():
        if key not in wanted:
            continue
        target = inherited(cls, row, "Hash_2B245EC6D20A64AA")
        if target and 1 < int(target[:4], 16) < 0x8000:
            targets[key] = int(target[:4], 16)
        flag = inherited(cls, row, "Hash_BC7D59ECBB20868D")
        if flag and int(flag[:2], 16):
            finishers.add(key)
        holder, field = owner(cls, row, "Hash_7AE8FEF77A54BB91")
        items = field.get("array", {}).get("items", [])
        if items:
            binary = binaries[id(holder)]
            markers[key] = [parse_marker(bytes.fromhex(i), lambda at: binary[at:binary.index(0, at)].decode("latin1"))
                            for i in items]
    return targets, finishers, markers


def by_round(rows: list) -> dict:
    """A contest's marker lists by round: each of its vault rows is one round, numbered in its locator names
    (`_round_01_`, `_round01_`, `_rd02_`); one row without a number takes the only round left. {round: [marker]}."""
    out, unnumbered = {}, []
    for markers in rows:
        found = [int(n) for m in markers for n in re.findall(r"_(?:round_?|rd)0?(\d)(?!\d)", m.get("locator", ""), re.I)]
        if found:
            out.setdefault(max(set(found), key=found.count), []).extend(markers)
        elif markers:
            unnumbered.append(markers)
    left = [n for n in range(1, len(out) + len(unnumbered) + 1) if n not in out]
    if len(unnumbered) == 1:
        out[left[0]] = unnumbered[0]
    return out


def local_markers(reference: Path, game: Path, work: Path, ids: set, rounds: dict | None = None) -> dict:
    """{challenge id (casefolded): [marker]} from the challenge's own vault (`db/challenge_local_data/<id>`): its
    challenge parameters row's VisualIndicators, the markers no skaterschema row names (Clock-Knocker's chevrons).
    Shown for the whole run, like the challenge's other VisualIndicators (inferred: the handler is not traced)."""
    from asset_pipeline.teleporters import _sources
    from asset_pipeline.vlt import convert

    names = (reference / "tools/asset_pipeline/names.txt").read_text(encoding="utf-8").splitlines()
    schema = work / "schema/data/db/skaterschema"
    parameters = "Hash_46A56ADDF284C381"
    out = {}
    folder = work / "local"
    folder.mkdir(parents=True, exist_ok=True)
    for _, archive in _sources(game, ()):
        entries = {e.path.replace("\\", "/").lower(): e for e in archive.entries}
        for key in ids:
            base = f"data/db/challenge_local_data/{key}"
            if key in out or base + ".vlt" not in entries or base + ".bin" not in entries:
                continue
            stem = folder / key
            for suffix in (".vlt", ".bin"):
                stem.with_suffix(suffix).write_bytes(archive.read(entries[base + suffix]))
            binary = stem.with_suffix(".bin").read_bytes()
            found, contest = [], []
            for row in convert(schema, stem, names)["collections"]:
                # The second class holds a contest's (and demo's) rounds.
                if row["class"] not in (parameters, "Hash_1E04F6C0A209B06A"):
                    continue
                items = (row["fields"].get("Hash_7AE8FEF77A54BB91", {}).get("array") or {}).get("items", [])
                markers = [parse_marker(bytes.fromhex(i), lambda at: binary[at:binary.index(0, at)].decode("latin1"))
                           for i in items]
                (found if row["class"] == parameters else contest).append(markers)
            out[key] = [m for markers in found for m in markers]
            if rounds is not None and contest:
                rounds[key] = by_round(contest)
    return out


def hull_markers(names: list, hull: dict, shared: dict) -> tuple:
    """A tutorial's markers resolved. `names`: [(objective key, [marker])]; `hull`: its arenas' splines and locators;
    `shared`: the game's ribbon shapes. A spline marker is centred on its shape and placed back by its matrix. Returns
    ({objective key: [marker]}, {spline id: spline}, missing names)."""
    out, splines, missing = {}, {}, []
    for key, markers in names:
        for m in markers:
            if "spline" in m:
                spline = hull["splines"].get(m["spline"]) or shared.get(m["spline"])
                if spline is None:
                    missing.append(m["spline"])
                    continue
                middle = [(a + b) / 2 for a, b in zip(spline["min"], spline["max"])]
                splines[m["spline"]] = dict(
                    kind=spline["kind"],
                    segments=[[c3, c2, c1, [v - c for v, c in zip(c0, middle)]] for c3, c2, c1, c0 in spline["segments"]])
                matrix = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [*middle, 1]]
                out.setdefault(key, []).append(dict(spline=m["spline"], matrix=matrix))
            else:
                matrix = hull["locators"].get(m["locator"])
                if matrix is None:
                    missing.append(m["locator"])
                    continue
                out.setdefault(key, []).append(dict(indicator="Hash_%016X" % m["indicator"],
                                                    colour="Hash_%016X" % m["colour"], matrix=matrix))
    return out, splines, missing


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "tutorial-volumes-work")
    a = ap.parse_args()
    reference = a.reference.resolve()
    sys.path[:0] = [str(reference / "tools"), str(reference),
                    str(reference / "tools/vendor/university/tools/vanilla_map_extraction/tools")]
    from asset_pipeline.map_volumes import arena_volumes, stream_arenas
    from asset_pipeline.teleports import location_records
    from asset_pipeline.visual_indicators import SPLINES, arena_objects, parse_splines
    from owned_game.big import BigArchive

    missions = next(a.game.resolve().rglob("missions.big"))
    doc = json.loads((a.assets / "private" / "challenges.json").read_text(encoding="utf-8"))
    archive = BigArchive(missions)
    out, hulls, missing = {}, {}, 0
    # Phase 5 CM1: the markers of the other families come from their hulls too (a Hall of Meat single player row `_sp` uses
    # the hull of its id without the suffix; an anywhere row has none).
    rows = [("tutorials", r) for r in doc.get("tutorials", [])]
    for family in ("films", "photos", "hall_of_meats", "follow_the_leaders"):
        rows += [(family, r) for r in doc.get(family, [])]
    # Phase 5 CL: the own the lot activities (tools/otl_activities.py) have the same objective fields.
    otl = a.assets / "private" / "otl-activities.json"
    if otl.is_file():
        rows += [("otl_activities", r) for r in json.loads(otl.read_text(encoding="utf-8")).get("otl_activities", [])]
    # The start chain's park lessons and films (tools/career_start_rows.py, run first): their markers only (the rows carry
    # their own volumes), from the hull under the chain's internal name.
    start = a.assets / "private" / "career-start.json"
    chain_hulls = {}
    if start.is_file():
        sys.path.append(str(Path(__file__).resolve().parent))
        from career_start_rows import HULLS as chain_hulls
        doc_start = json.loads(start.read_text(encoding="utf-8"))
        rows += [("start_chain", r) for f in ("tutorials", "films") for r in doc_start.get(f, [])]
    for family, row in rows:
        key = row["id"]
        hull = hulls[key] = dict(splines={}, locators={})
        named = set(re.findall(r'"DIST_[A-Za-z]+\|([A-Za-z0-9_]+)"', json.dumps(row), re.I)) if family == "tutorials" else set()
        if family == "tutorials" and not named:
            out[key] = []
            continue
        # Hall of Meat 8 single player (hom_univ_08_sp) requires hom_univ_09's hull (its bank row's RequiredChallengeHull).
        name = {"hom_univ_08_sp": "hom_univ_09"}.get(key, key.removesuffix('_sp')) if family == 'hall_of_meats' else chain_hulls.get(key, key)
        prefix = f"data/content/missions/{name}/"
        folder = a.work / name
        folder.mkdir(parents=True, exist_ok=True)
        entries = [e for e in archive.entries if e.path.replace("\\", "/").casefold().startswith(prefix)]
        for e in entries:
            (folder / Path(e.path.replace("\\", "/")).name).write_bytes(archive.read(e))
        found = {}
        if entries:
            for _, _, arena in stream_arenas(folder):
                if any(kind == SPLINES for kind, _, _ in arena_objects(arena)):
                    hull["splines"].update(parse_splines(arena))
                hull["locators"].update((r["locator"], r["matrix"]) for r in location_records(arena))
                for v in arena_volumes(arena, strict=False):
                    if v["name"] in named:
                        v.pop("full_name", None)
                        found[v["name"]] = v
        lost = sorted(named - set(found))
        missing += len(lost)
        if family == "tutorials":
            print(f"{key}: {len(found)} of {len(named)} named volumes" + (f"; not in the hull: {', '.join(lost)}" if lost else ""))
            out[key] = [found[n] for n in sorted(found)]
    def objectives_of(row):
        o = row.get("objectives") or []
        return o if isinstance(o, list) else (o.get("owned") or []) + (o.get("killed") or [])
    keys = {o["key"].casefold(): o["key"] for _, row in rows for o in objectives_of(row)}
    # Phase 5 CM2: the challenge's own VisualIndicators (retail's setup adds them for the whole run: 6 Industrial films and photos).
    keys.update({row["id"].casefold(): row["id"] for _, row in rows})
    challenges = [r["id"] for f in doc if isinstance(doc[f], list) for r in doc[f] if isinstance(r, dict) and "id" in r]
    icons = {i.casefold(): None for i in challenges}
    counts, finishing, wanted_markers = objective_fields(reference, a.game.resolve(), a.work, set(keys), icons)
    world_icons = {i: icons[i.casefold()] for i in challenges if icons.get(i.casefold())}
    print(f"world icons: {len(world_icons)} of {len(challenges)} challenges")
    # A Hall of Meat single player row `_sp` may have its vault under the id without the suffix.
    own = local_markers(reference, a.game.resolve(), a.work,
                        {n for _, row in rows for n in (row["id"].casefold(), row["id"].casefold().removesuffix("_sp"))})
    for _, row in rows:
        key = row["id"].casefold()
        extra_own = own.get(key) or own.get(key.removesuffix("_sp")) or []
        have = wanted_markers.setdefault(key, [])
        have += [m for m in extra_own if m not in have]
    targets = {keys[k]: n for k, n in counts.items()}
    finishers = sorted(keys[k] for k in finishing)
    shared = json.loads((a.assets / "private" / "visual-indicators.json").read_text(encoding="utf-8"))["splines"]
    markers, splines = {}, {}
    side = {}

    def side_hull(name):
        """A mission hull no row owns (its locators and splines), read on demand: an objective's markers may sit at
        locators of another challenge's hull (Darkslides' arrows are tut_sksc_05's, Hall of Meat 8's are hom_univ_09's)."""
        if name not in side:
            hull = side[name] = dict(splines={}, locators={})
            folder = a.work / "_side" / name
            folder.mkdir(parents=True, exist_ok=True)
            prefix = f"data/content/missions/{name}/"
            entries = [e for e in archive.entries if e.path.replace("\\", "/").casefold().startswith(prefix)]
            for e in entries:
                (folder / Path(e.path.replace("\\", "/")).name).write_bytes(archive.read(e))
            if entries:
                for _, _, arena in stream_arenas(folder):
                    if any(kind == SPLINES for kind, _, _ in arena_objects(arena)):
                        hull["splines"].update(parse_splines(arena))
                    hull["locators"].update((r["locator"], r["matrix"]) for r in location_records(arena))
        return side[name]

    def candidates(lost_names, row_id):
        """The hull names a locator name may belong to: its stem before `_vi_`/`_vis_`, and that stem shortened word by
        word down to three words (`film_univ_02_grind_vis_2` -> film_univ_02_grind, film_univ_02)."""
        out = []
        for n in lost_names:
            parts = re.split(r"_vis?_", n)[0].split("_")
            for end in range(len(parts), 2, -1):
                stem = "_".join(parts[:end])
                if stem not in out:
                    out.append(stem)
        return out

    for _, row in rows:
        names = [(o["key"], wanted_markers.get(o["key"].casefold(), [])) for o in objectives_of(row)]
        names.append((row["id"], wanted_markers.get(row["id"].casefold(), [])))
        found, shapes, lost = hull_markers(names, hulls[row["id"]], shared)
        if lost:
            # The names in other hulls: the hull its name starts with, and the ones the other rows already read.
            extra = dict(splines={}, locators={})
            for other in candidates(lost, row["id"]):
                h = side_hull(other)
                extra["splines"].update(h["splines"])
                extra["locators"].update(h["locators"])
            for other in hulls.values():
                extra["splines"].update({k: v for k, v in other["splines"].items() if k not in extra["splines"]})
                extra["locators"].update({k: v for k, v in other["locators"].items() if k not in extra["locators"]})
            merged = dict(splines={**extra["splines"], **hulls[row["id"]]["splines"]}, locators={**extra["locators"], **hulls[row["id"]]["locators"]})
            found, shapes, lost = hull_markers(names, merged, shared)
        markers.update(found)
        if shapes:
            splines[row["id"]] = shapes
        count = sum(map(len, found.values()))
        if count or lost:
            print(f"{row['id']}: {count} markers" + (f"; not found: {', '.join(sorted(set(lost)))}" if lost else ""))
    # The families whose rows carry no marker list in our export: their own vault's markers, placed by their hulls.
    run_markers = {}
    others = [r for f in ("races", "contests", "challenges", "one_ups", "own_the_lots") for r in doc.get(f, [])]
    rounds = {}
    found_own = local_markers(reference, a.game.resolve(), a.work, {r["id"].casefold() for r in others}, rounds)
    for row in others:
        key = row["id"]
        # (pack name, markers): the whole run, then a contest's rounds as `<id>/<round>`.
        lists = [(key, found_own.get(key.casefold()) or [])]
        lists += [(f"{key}/{n}", m) for n, m in sorted(rounds.get(key.casefold(), {}).items())]
        lists = [(name, m) for name, m in lists if m]
        if not lists:
            continue
        hull = side_hull(key)
        for name, wanted_here in lists:
            found, shapes, lost = hull_markers([(name, wanted_here)], hull, shared)
            if lost:
                # The hull a locator is named after (contests: `street_dtwn_01` under `street_dwtn_01`, `vert_ind_01`).
                merged = dict(splines=dict(hull["splines"]), locators=dict(hull["locators"]))
                for other in candidates(lost, key):
                    h = side_hull(other)
                    for part in ("splines", "locators"):
                        merged[part].update({k: v for k, v in h[part].items() if k not in merged[part]})
                found, shapes, lost = hull_markers([(name, wanted_here)], merged, shared)
            if found:
                run_markers[name] = found[name]
            if shapes:
                splines.setdefault(key, {}).update(shapes)
            print(f"{name}: {len(found.get(name, []))} run markers" + (f"; not found: {', '.join(sorted(set(lost)))}" if lost else ""))
    target = a.assets / "private" / "tutorial-volumes.json"
    target.write_text(json.dumps({"format": FORMAT, "version": VERSION, "tutorials": out, "targets": targets,
                                  "finishers": finishers, "markers": markers, "splines": splines, "run_markers": run_markers, "world_icons": world_icons}), encoding="utf-8")
    print(f"wrote {target}: {sum(map(len, out.values()))} volumes, {missing} names missing, targets {targets}, "
          f"finishers {finishers}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
