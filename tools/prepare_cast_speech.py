#!/usr/bin/env python3
"""The follow the leader hint voices, the 1-Up pros' lines and the contests' announcer, for `vita-bake speech` (Phase 5 C10,
CU, the team events' batch 2).

The leaders of a follow the leader challenge talk through the main cast's speech events 308 (follow chatter), 309
(falling behind) and 310 (passing). Upstream setup decodes only the main cast's free-roam events, so these three are
not in `<install>/assets/private/audio/speech/maincast/` after step 3. This tool decodes them with setup's own reader
and decoder (imported read-only from the reference checkout, no bytecode written there) into the same folder, and
`vita-bake speech` then bakes them into `speech.pak`. The contests' commentator (`announcerspeech.big`) is not decoded by
setup either, but for one event; this tool adds the lines a contest asks for (at most 3 takes a clip) to
`<install>/assets/private/audio/speech/announcer/`:

    tools/prepare_cast_speech.py --game ../game_data/skate3_x360 --assets $INSTALL/assets \
        [--reference ../skate-3-rust-engine] [--vgmstream PATH] [--work ../game_data/cast-speech-work]

About 3 MB of PCM per voice set, 12 clips of 5 to 25 takes. `--vgmstream` is the `vgmstream-cli` setup downloaded in
step 3 (looked up on PATH, then under `../game_data/prepared/tools/`, when not given); with none found the
tool downloads the release setup pins (r2117, Linux build, SHA-256 checked) into the work folder. The output is
decoded game audio from your own copy: never commit it.
"""
import argparse
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
from player_inputs import find_vgmstream  # noqa: E402

# 308-310: follow the leader; 1201-1239: the 1-Up pro's lines (PlaySkaterSpeech).
EVENTS = {308, 309, 310} | set(range(1201, 1240))
# The announcer events (by their script line) a contest asks for; `vita-bake speech` (audio.rs ANNOUNCER_LINES) has the same.
ANNOUNCER_LINES = {'307', '403', '408', '411', '413', '415', '424', '425', '436', '442', '481', '482', '483'}
ANNOUNCER_TAKES = 3


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--game", required=True, type=Path, help="the extracted game folder (step 2)")
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--vgmstream", type=Path)
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "cast-speech-work")
    args = ap.parse_args()

    archive = args.game / "data/audio/english/maincastspeech.big"
    index_path = args.assets / "private/audio/speech/maincast.json"
    if not archive.is_file():
        raise SystemExit(f"{archive}: not found (is --game the extracted game folder?)")
    if not index_path.is_file():
        raise SystemExit(f"{index_path}: not found (run step 3 first)")
    sys.path.insert(0, str(args.reference / "tools"))
    sys.path.insert(0, str(args.reference))
    from asset_pipeline.audio_export import _decode
    from asset_pipeline.world_audio import decode_speech

    work = args.work
    vgmstream = find_vgmstream(args.vgmstream, args.reference.resolve(), work)
    index = json.loads(index_path.read_text(encoding="utf-8"))
    out = args.assets / "private/audio/speech/maincast"
    out.mkdir(parents=True, exist_ok=True)
    (work / "speech").mkdir(parents=True, exist_ok=True)
    written = decode_speech(archive, index, out, work / "speech", vgmstream, _decode, print, events=EVENTS)
    print(f"{written} takes of events {sorted(EVENTS)} in {out}")

    index = json.loads((args.assets / "private/audio/speech/announcer.json").read_text(encoding="utf-8"))
    wanted = {clip for event in index["rules"]["events"] if event["name"].split("_")[0] in ANNOUNCER_LINES
              for record in event["records"] for clip in record["clips"]}
    clips = [{**c, "takes": c["takes"][:ANNOUNCER_TAKES]} for c in index["clips"] if c["id"] in wanted]
    out = args.assets / "private/audio/speech/announcer"
    out.mkdir(parents=True, exist_ok=True)
    written = decode_speech(args.game / "data/audio/english/announcerspeech.big", {"clips": clips}, out, work / "announcer",
                            vgmstream, _decode, print, events={c["event"] for c in clips})
    print(f"{written} announcer takes of {len(clips)} clips in {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
