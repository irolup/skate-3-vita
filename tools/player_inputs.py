"""Where a player's own files are, for the data tools of the README's guide: the DLC packages and the audio decoder.

The guide keeps everything in `../game_data`: the extracted disc (`skate3_x360`), the DLC packages if the player has any
(`dlc`, next to the disc, where the reference project's setup looks too) and the prepared data (`prepared`).
"""
import hashlib
import os
import shutil
import stat
import sys
import urllib.request
import zipfile
from pathlib import Path


def dlc_folder(game: Path, given: Path | None = None) -> Path | None:
    """The DLC packages: `given` (--dlc), else SKATE3_DLC_DIR, else `dlc` next to the extracted disc, else none."""
    if given is not None:
        if not given.is_dir():
            raise SystemExit(f"{given}: no such folder")
        return given.resolve()
    for candidate in (os.environ.get("SKATE3_DLC_DIR"), game.absolute().parent / "dlc"):
        if candidate and Path(candidate).is_dir():
            return Path(candidate).resolve()
    return None


def dlc_bigs(reference: Path, folder: Path | None, work: Path) -> list:
    """The packages' BIG archives: copied out of the console's package files with the reference's reader, or the loose
    `.big` files of packages that are already unpacked."""
    if folder is None:
        return []
    for path in (str(reference), str(reference / "tools")):
        if path not in sys.path:
            sys.path.insert(0, path)
    from tools.asset_pipeline import dlc
    return sorted(dlc.extract_bigs(folder, work)) or sorted(folder.rglob("*.big"))


def find_vgmstream(given: Path | None, reference: Path, work: Path) -> Path:
    """vgmstream-cli: `given` (--vgmstream), else the one on PATH, else the one step 3's converter downloaded, else the
    release the reference pins (downloaded to `work`)."""
    if given:
        return given.resolve()
    on_path = shutil.which("vgmstream-cli")
    if on_path:
        return Path(on_path)
    game_data = Path(__file__).resolve().parent.parent.parent / "game_data"
    for folder in (game_data / "prepared/tools/vgmstream-cli", game_data / "tools/vgmstream"):
        found = next((p for p in folder.rglob("vgmstream-cli") if p.is_file()), None)
        if found:
            return found
    for path in (str(reference), str(reference / "tools")):
        if path not in sys.path:
            sys.path.insert(0, path)
    from asset_pipeline.install import PLATFORM_TOOLS
    url, sha = PLATFORM_TOOLS["linux"]["vgmstream-cli"]
    work.mkdir(parents=True, exist_ok=True)
    archive = work / "vgmstream-linux.zip"
    if not archive.is_file():
        print(f"downloading {url}")
        archive.write_bytes(urllib.request.urlopen(url).read())
    if hashlib.sha256(archive.read_bytes()).hexdigest() != sha:
        raise SystemExit(f"{archive}: not the release setup pins (SHA-256 differs); delete it and run again")
    folder = work / "vgmstream"
    with zipfile.ZipFile(archive) as z:
        z.extractall(folder)
    tool = next(folder.rglob("vgmstream-cli"))
    tool.chmod(tool.stat().st_mode | stat.S_IXUSR)
    return tool
