# skate-3-vita

A PS Vita Skate 3 port of the [skate-3-rust-engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) from the Xbox 360 Skate 3.

The career is in: the challenges on the map, the tutorials, contests, races, films, photos, Own the Lot, Hall of Meat, 1-Ups, your team, the rewards and unlocks, the story scenes, the announcer and the soundtrack. If you own the game's DLC, its maps, challenges and clothes work too. Not in the game yet: online play.

**Known issues:** in DownTown with traffic, AI skaters and pedestrians all on, the simulation runs slightly over its time budget and drops some ticks. Graphics are reduced to fit the Vita: low-resolution textures, baked lighting, and only your skater casts a moving shadow.

The controls are in [docs/controls.md](docs/controls.md).

## Making your own game data

The game needs files made from **your own** Xbox 360 copy of Skate 3. It currently only works on Linux. You'll end up with a folder of `.pak` files that you copy onto your console.

### What you need

- Your own Xbox 360 disc of Skate 3, as an ISO file.
- Optional: the DLC packages you own (step 2 lists them).
- About 35 GB of free space on your computer, and 2.4 GB on your Vita's memory card (2.7 GB with every DLC).
- A few tools. On Linux, open a terminal and run:

  ```sh
  sudo apt install git curl unzip build-essential cmake ffmpeg python3 python3-numpy python3-pil
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```

  The second line installs [Rust](https://rustup.rs). Close the terminal and open a new one afterwards.

### Step 1 : download this project and set up the folders

```sh
mkdir skate && cd skate
git clone https://github.com/irolup/skate-3-vita skate_vita
cd skate_vita
scripts/setup-references.sh
mkdir -p ../game_data
```

`setup-references.sh` downloads the reference project this port's game logic is translated from, at the exact version this port is built against: you need its converter for your disc. It also downloads a few Vita development tools you can ignore. You should now have:

```
skate/
├── skate_vita/
├── skate-3-rust-engine/
└── game_data/
```

Run every command below from inside `skate_vita/`, in the same terminal window: later steps reuse the names the earlier ones set (`INSTALL`, `GAME`, `OUT`). If you close the terminal, run the lines that set them again.

### Step 2 : extract your ISO

Build the extraction tool, then extract your ISO with it. Replace `/path/to/Skate 3.iso` with your own file, and keep the quotes:

```sh
git clone https://github.com/XboxDev/extract-xiso ../game_data/tools/extract-xiso
cmake -S ../game_data/tools/extract-xiso -B ../game_data/tools/extract-xiso/build
cmake --build ../game_data/tools/extract-xiso/build
../game_data/tools/extract-xiso/build/extract-xiso -x "/path/to/Skate 3.iso" -d ../game_data/skate3_x360
```

CMake may print a "deprecated" warning while it builds; that's harmless. Extracting unpacks about 6 GB of disc files into `../game_data/skate3_x360/`. You should see a `default.xex` file in it.

**If you own DLC**, copy its packages from your Xbox 360's storage into `../game_data/dlc`. On the console they are in `Content/0000000000000000/454108E6/00000002/`, one file with a long name for each package; copy them as they are, without renaming or unpacking them. Every later step finds that folder by itself. If you have no DLC, skip this: nothing below changes.

| Package | What it adds on the Vita |
|---|---|
| San Van Party Pack | the Art Gallery with its challenges, and Zen Plaza |
| After Dark | the Sanitarium with its challenges |
| Danny Way's Hawaiian Dream | Danny Way's Mega Compound with its challenges |
| Maloof Money Cup 2010 NYC | the New York Maloof Money Cup park with its challenges |
| Skate.Create Upgrade Pack | the Back Lot and Downtown Night parks |

The clothes and boards in these packages go to the shops. The game's other packages add nothing here, but they do no harm in the folder.

### Step 3 : convert the disc into Vita-ready data

The converter is a Python tool from the reference project. It's the longest step (5 to 15 minutes on a fast computer, more on a slow one), and it downloads the sound decoder it needs by itself:

```sh
GAME=../game_data/skate3_x360
python3 ../skate-3-rust-engine/tools/prepare_assets.py --game-root $GAME --output ../game_data/prepared --game-exe /bin/true
```

It prints its progress as it goes, and near the start it says which DLC folder it found. `--game-exe /bin/true` skips a few extra parts that need a Windows program; the Vita version makes them its own way or doesn't need them. The last line should be `Setup complete (3 warnings ...)`. Check which parts it left out:

```sh
python3 tools/check_setup.py ../game_data/prepared
```

It should end with `everything the Vita needs is there`. Then save where the converter put everything:

```sh
INSTALL=../game_data/prepared/$(python3 -c "import json; print(json.load(open('../game_data/prepared/installation.json'))['directory'])")
echo $INSTALL
```

The menus also need the menu tables, which are read from your disc's `default.xex`. This builds a small tool from the reference project of step 1 and runs it (the first time, Rust downloads what it needs, which takes a minute):

```sh
cargo run --release --manifest-path tools/menu-tables/Cargo.toml -- $GAME/default.xex $INSTALL/assets/private/menu-tables.json
```

It should end with a line like `menu-tables.json: 47 pause items, 35 settings rows, 8 modes`.

### Step 4 : export what the converter leaves out

These are small tools that read one thing each from your disc (and your DLC). They take about 10 minutes in all. Every block stops at the first tool that fails and names it, so you can see what went wrong and run that block again.

**The menus and the HUD.** The game's own front-end movies, the reward pictures, the Hall of Meat's score rows, then three HUD screens (the manual meter, the trick analyzer and the minimap):

```sh
for tool in prepare_menu_screens unlock_pictures prepare_homscoring; do
    python3 tools/$tool.py --game $GAME --assets $INSTALL/assets || { echo "STOPPED: $tool failed"; break; }
done
C=$INSTALL/assets/private/stock/skater-collections.json
for s in hud2/manualmeter hud2/trickanalyser hud2/hudminimap; do
    python3 tools/prepare_ui_screen.py --game $GAME --collections $C --output ../game_data/ui-screens --bundle data/fe/source/screens/$s &&
    python3 tools/link_ui_screen.py --game $GAME --collections $C --output ../game_data/ui-screens --screen ${s##*/} || { echo "STOPPED: $s failed"; break; }
done
```

**The character customisation.** The clothes, hair and faces, the 3D set the skater stands on, the shops' pictures, and the tattoos and logos. The first line is the reference project's own exporter:

```sh
(cd ../skate-3-rust-engine && python3 -m tools.asset_pipeline.customiser_setup --game $GAME --assets $INSTALL/assets)
for tool in cas_dlc cas_set cas_thumbs cas_stamps; do
    python3 tools/$tool.py --game $GAME --assets $INSTALL/assets || { echo "STOPPED: $tool failed"; break; }
done
```

`cas_dlc` prints a list of errors for models your packages don't hold; that's normal, and without DLC it says it has nothing to add. The last lines look like `2261 thumbnails (36176 KiB of DXT5) in ...` (2082 without DLC) and `9 more tattoos and 233 logos decoded into ...`.

**The objects and the career.** The catalogue of objects for the Object Dropper and skate.Park, then what the challenges need: their names and cameras, the start of the career, Own the Lot's activities, the tutorials, the missions' objects, the map's teleporters, and the voices. Keep them in this order:

```sh
for tool in prepare_object_catalog career_dlc_names signup_cameras career_start_rows otl_activities tutorial_volumes mission_objects teleporter_slots prepare_cast_speech post_audio; do
    python3 tools/$tool.py --game $GAME --assets $INSTALL/assets || { echo "STOPPED: $tool failed"; break; }
done
```

The first one takes a few minutes and ends with `object-catalog: 661 items`. Its one failure, for `SkatePark_Spawner`, is normal: that piece has no model.

When all three blocks are done you can delete the `../game_data/*-work` folders (about 6 GB): they only hold unpacked files, which the tools make again if they need them.

### Step 5 : build vita-bake and bake the packs

`vita-bake` is this repo's own tool. The first line builds it (the first time, Rust downloads what it needs, which takes a few minutes); the `$B` lines then bake each pack. Apart from `billboards`, which goes before `career`, they're independent: if one fails you can fix it and re-run just that one:

```sh
cargo build --release -p vita-bake
OUT=../game_data/SKATEVITA
B=target/release/vita-bake
$B sim        $INSTALL/assets $OUT
$B skater     $INSTALL/assets/private/skater.glb $OUT
$B ui         $INSTALL/assets $OUT ../game_data/ui-screens
$B maps       $INSTALL $OUT
$B district   $INSTALL $OUT
$B props      $INSTALL $OUT
$B living     $INSTALL $OUT
$B water      $INSTALL $OUT
$B audio      $INSTALL/assets/private/audio $OUT
$B ambience   $INSTALL/assets/private/audio $OUT
$B trickguide $INSTALL $OUT
$B catalog    $INSTALL $OUT
$B cas        $INSTALL $OUT
$B billboards $INSTALL $INSTALL/maps
$B career     $INSTALL $OUT
$B speech     $INSTALL/assets $OUT
$B nis        $INSTALL/assets $OUT
$B movies     $INSTALL/assets $OUT/movies
```

The music is two more packs. They're optional, and together they take 690 MB on the card:

```sh
VGM=$(command -v vgmstream-cli || find ../game_data/prepared/tools -name vgmstream-cli -type f | head -n 1)
$B music      $GAME/data/audio/music $VGM $OUT
$B music-live $GAME/data/audio/music $VGM $INSTALL/assets $OUT
```

| Line | What it makes | Size |
|---|---|---|
| `sim` | the simulation data | 24 MB |
| `skater` | the skater and board model | 1 MB |
| `ui` | the HUD, the menus and the reward pictures from step 4 | 128 MB |
| `maps` | the 7 small skateparks, and the 4 small DLC maps you own | 72 MB, 150 MB with DLC |
| `district` | the 3 big campaign districts (University, DownTown and Industrial), and the 3 big DLC maps you own | 570 MB, 750 MB with DLC |
| `props` | the movable objects in the districts | 18 MB |
| `living` | traffic, pedestrians and AI skaters | 47 MB |
| `water` | the water of the districts and the stadium's LED boards | 1 MB |
| `audio` | the board's own sounds | 64 MB |
| `ambience` | the ambient city sounds | 260 MB |
| `trickguide` | the Trick Guide's 3D demo: its set and the skater's trick animations | 30 MB |
| `catalog` | the Object Dropper's objects and the skate.Park layouts. Without it the dropper and skate.Park don't work | 47 MB |
| `cas` | the character customisation: the clothes, hair and faces, the set, the shops' pictures, and the tattoos and logos. Without it the skater is the stock one and the shops (Slappy's, Back Alley Pete's) don't open | 180 MB |
| `billboards` | the places on the buildings where your career photos go up. It writes into `INSTALL`, and `career` reads it | - |
| `career` | the career and its challenges. Without it there's no career | 9 MB |
| `speech` | the announcer and the characters' lines during challenges | 30 MB |
| `nis` | the story scenes, and the pros you can play in Free Play | 118 MB |
| `movies` | the intro movies and the camera's preview | 124 MB |
| `music` | the game's songs, while you skate and in the Music Player | 314 MB |
| `music-live` | the music that follows what you do in the world and in races | 371 MB |

When it's done, `../game_data/SKATEVITA` holds about 2.4 GB (2.7 GB with every DLC): `.pak` files, a matching `.idx` file for each, two small `.txt` files and the `movies` folder. That's your complete game data.

### Step 6 : copy it to your Vita

Close the game, then copy everything inside `../game_data/SKATEVITA` onto your console, into `ux0:data/SKATEVITA/`, with the `movies` folder and the `.idx` files. Install the game's VPK if you haven't already.

Two things your console needs, like most homebrew that uses vitaGL:

- **Enable Unsafe Homebrew** turned on in *HENkaku Settings*. VitaShell warns that the game uses extended permissions when you install it: accept it. The game needs them to read the shader compiler below.
- The shader compiler, `libshacccg.suprx`, in `ur0:data/`, `ur0:data/external/` or `ux0:data/`. If the game crashes as soon as it starts, this file may be missing or damaged: install it again.

If that folder is already on your console, copy over it and say yes to replacing files. **Don't delete it first:** the game keeps your saves there too (your career, skaters, settings, parks, photos and replays).

### Play your own music

You can skate to your own songs. There's nothing to convert:

1. Start the game once, then close it. It makes the folder `ux0:data/SKATEVITA/music/`.
2. Copy your MP3 files into that folder. Folders inside it are fine too.
3. Start the game. Your new songs play first, then they mix with the game's own.

In the game:

- **Skip a song:** hold a finger on the left half of the rear touchpad, then press right (next) or left (previous) on the d-pad.
- **Pick a song or turn one off:** pause, then *Options* > Music Player > Playlist Mode. Your songs are at the top.
- **Hear only your songs, or none of them:** pause, then *Options* > Game Settings > Audio > My music.

The song and artist names come from the MP3's own tags. A file without tags can be named `Artist - Song.mp3`. The game's letters are Latin only: a name in other letters, like Japanese, shows the file's name instead.

Only MP3 works. Convert other files first, for example with `ffmpeg -i song.flac -b:a 192k song.mp3`. The game reads up to 500 songs, and you don't need the `music` pack for this.

### Already made your game data with an earlier version?

You don't have to start over. Update this project and the reference project:

```sh
git pull
git -C ../skate-3-rust-engine fetch origin 3a099ce93cb6dd3191660ef1f02b87fa34b7724d
git -C ../skate-3-rust-engine checkout 3a099ce93cb6dd3191660ef1f02b87fa34b7724d
rm -rf ../game_data/prepared/tools/vgmstream-cli ../game_data/ui-screens ../game_data/menu-movies-work
```

The last line removes three things the older guide made. The important one is the sound decoder: the converter now downloads its own, and with the old one in its place it would leave out every sound. The other two are old menu screens, which step 4 makes again.

Then run steps 3 to 6 again, with the same commands, from the top of each step (`sudo apt install ffmpeg` first if you don't have it yet). Step 3's converter updates `../game_data/prepared` in place: it rebuilds what changed, keeps the rest, and removes the old copy when it's done. Its inner folder gets a new name, so run the `INSTALL=` line again too. Bake every pack again, and install the newest VPK along with them: new packs and an older version of the game don't work together.

If you get a DLC package later, add it to `../game_data/dlc` and do the same.

## Building from source

To build it yourself you need Linux, [VitaSDK](https://vitasdk.org) with `VITASDK` set (it provides vitaGL, vitashark and mathneon), Rust nightly with `rust-src`, and [cargo-vita](https://github.com/vita-rust/cargo-vita) with the binary-FTP patch in [docs/patches](docs/patches) (stock cargo-vita 0.2.2 corrupts uploads). [docs/toolchain.md](docs/toolchain.md) has the details.

- `scripts/vita-run.py` builds the game, installs it over the app on a Vita running [vitacompanion](https://github.com/devnoname120/vitacompanion) (with `VITA_IP` set) and shows its log.
- For a VPK, run `cargo vita build vpk -- --release -p skate-vita` in the environment that `sdk_env()` in `scripts/vita-test.py` sets up (VitaSDK on `PATH`, and the `list-ilp` scheduler flag the simulation's speed relies on).

Run `scripts/install-hooks.sh` once after cloning: it installs a check that stops any commit containing game data.

## AI usage

AI coding tools were used to build this port. The knowledge of how Skate 3 works comes from [skate-3-rust-engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) and the reverse-engineering work behind it.

## Thanks

- [Tezla55](https://github.com/tezla55/skate-3-vita), who found why the game crashed at launch on some consoles (the app could not read the shader compiler) and how to fix it.

## License

This project is under the [GNU General Public License v3.0](LICENSE) (GPL-3.0-only), like [skate-3-rust-engine](https://github.com/SK8-ENGINE/skate-3-rust-engine), which most of its game logic is ported from. [PROVENANCE.md](PROVENANCE.md) lists what was taken from it and from the other projects this one builds on.

Skate and Skate 3 belong to Electronic Arts. This is an unofficial fan project, not affiliated with or endorsed by EA, and it contains none of the game's files.
