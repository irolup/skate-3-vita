#!/usr/bin/env python3
"""The cutscenes' own audio that upstream's setup does not export, for `vita-bake nis`.

A scene's camera track names its audio line (AUDIO_POST_ID). Most are speech lines of nis.big; the win scenes, the
dominate intros, the billboards and a few more are in `data/audio/post.big` (`99_<id>_<name>.sns`, headers in
postresident.big).

    tools/post_audio.py --game ../game_data/skate3_x360 --assets <install>/assets
                        [--vgmstream <vgmstream-cli>] [--reference <the pinned checkout>]

writes ASSETS/private/audio/speech/post/<id>.wav. Data from the user's own game: never commit it.
"""
import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
from player_inputs import find_vgmstream  # noqa: E402


def main() -> int:
    here = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--game", required=True, type=Path)
    ap.add_argument("--assets", required=True, type=Path, help="<install>/assets")
    ap.add_argument("--vgmstream", type=Path, help="vgmstream-cli (default: on PATH, else the one step 3 downloaded)")
    ap.add_argument("--reference", type=Path, default=here.parent / "skate-3-rust-engine")
    ap.add_argument("--work", type=Path, default=here.parent / "game_data" / "post-audio-work")
    a = ap.parse_args()
    vgmstream = find_vgmstream(a.vgmstream, a.reference.resolve(), a.work.resolve())
    sys.path.insert(0, str(a.reference.resolve()))
    from tools.owned_game.big import BigArchive
    from tools.asset_pipeline.world_audio import _nested

    archive = BigArchive(a.game.resolve() / "data/audio/post.big")
    resident = _nested(archive, "postresident.big")
    headers = {Path(e.path).stem: resident.read(e) for e in resident.entries}
    out = a.assets.resolve() / "private/audio/speech/post"
    out.mkdir(parents=True, exist_ok=True)
    count = 0
    with tempfile.TemporaryDirectory() as work:
        for e in archive.entries:
            stem = Path(e.path).stem
            if not e.path.endswith(".sns") or stem not in headers:
                continue
            line = int(stem.split("_")[1])
            (Path(work) / f"{stem}.snr").write_bytes(headers[stem])
            (Path(work) / f"{stem}.sns").write_bytes(archive.read(e))
            subprocess.run([vgmstream, "-i", "-o", out / f"{line}.wav", f"{stem}.snr"], cwd=work,
                           check=True, stdout=subprocess.DEVNULL)
            count += 1
    print(f"{out}: {count} lines")
    return 0


if __name__ == "__main__":
    sys.exit(main())
