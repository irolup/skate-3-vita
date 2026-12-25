# Controls and menus

Skate 3's Xbox 360 controls, by physical position. Everything after the conversion of the Vita's pad and touch input to an Xbox state is the unchanged game logic, so the tricks, grinds and manuals work as in Skate 3.

## In play

| Vita | Xbox 360 | Used for |
|---|---|---|
| Left stick | Left stick | steer, lean, kick-turn, powerslide (full sideways), body spin in the air, grind balance, walking off the board |
| Right stick | Right stick | **flick-it tricks** (pull back and flick), crouch, manuals, board adjust in the air, grind up/down |
| Cross | A | push (hold for speed); recover after a bail; sprint off the board |
| Square | X | mongo push; jump off the board; plants |
| Circle | B | brake, powerslide; dismount |
| Triangle | Y | get off / on the board |
| L | LT | left grab, crouch (a digital press: full strength) |
| R | RT | right grab, throw the board (off the board) |
| Rear touch, left half (held) | LB | modifier; session markers |
| Rear touch, right half (held) | RB | grab the world: handplants, object grabs |
| Front touch, left / right half | L3 / R3 | bail chord (LT + RT + L3 + R3) |
| D-pad | D-pad | up/down as is; left/right as LB/RB if the setting is on |
| Start | Start | pause menu |
| Select + Start | | debug overlay (fps, tick time, heap, state) |

The rear touch zones and the front touch zones can be turned off, and the d-pad can stand in for LB/RB, in **Settings** (accidental rear-touch presses are common).

## Menus

The menus are the game's own. The d-pad moves between tabs and rows, Cross chooses, Circle goes back.

**Main menu:** *Main* tab: Skate, Challenge Map, Parks, Districts, Training (Skate School and the test course), Quit. *Learn* tab: Trick Guide, Controls, Stick calibration. *Options* tab: Game Settings. The DLC maps you baked are in the Challenge Map and in the lists.

**Pause menu (Start while skating):**

- *Main*: the Challenge Map, Edit Skaters (your team, its looks, the shops, new teammates), the career profile, Call Skater and Free Play. During a challenge, Restart Challenge and Quit Challenge come first. In Free Play the career rests: you pick who to skate as, and Resume Career goes back.
- *Create*: the Replay Editor, skate.Park, and Save Park inside a park.
- *Learn*: the Trick Guide, On Screen Help, Controls, Stick calibration.
- *Options*: Game Settings, the Music Player, Extras, New Career (starts over from the beginning: progress, unlocked items, stats, names and skaters are reset; saved parks and settings stay), Quit.

**Cheat codes:** *Options*, Extras, Enter Cheat Code. All in lower case:

| Code | What it does | Where |
| --- | --- | --- |
| `miniskaters` | Small skaters with big heads, hands and feet; enter it again to turn it off | Free Play |
| `mcfly` | Hoverboards: no trucks, no wheels; enter it again to turn it off | Free Play |
| `zombie` | Zombie pedestrians chase you; enter it again to turn it off | Free Play |
| `streetsweeper` | Every object you moved goes back to its place | Anywhere |
| `deadspacetoo` | Unlocks Isaac Clarke for Free Play | Anywhere |
| `dontbesomayo` | Accepted, but its clothes are not in the game's files, and the Miracle Whip objects are open already | Anywhere |

`miniskaters` and `mcfly` also end when you leave Free Play, as in the original game.

**Challenge Map:** pick a challenge to read its goals, then Sign Up (go there and start) or Teleport. The map, the minimap and the signs in the world show the challenges your career has opened. Finished ones are in the map's Completed tab and can be played again. The Own the Spot challenges open when you skate into them, after your first billboard photo.

**Game Settings** has the game's own rows plus three screens for the Vita: *Vita controls* (rear touch as LB/RB, d-pad left/right as LB/RB, front touch as L3/R3), *World* (traffic, pedestrians, AI skaters, physics, the Object Dropper's options, all customisation unlocked) and *Vita system* (board sounds, prop sounds, skater shadow, debug overlay, menu style). Saved on every change in `ux0:data/SKATEVITA/settings.bin`. If the menu packs are missing, a plain text menu with fewer rows takes over.

**Your own music:** put MP3 files in `ux0:data/SKATEVITA/music/` (folders inside it too; up to 500 songs) and start the game. New songs play first and switch the Music Player to its Playlist Mode. They are at the top of the Music Player's list, where each can be turned off or picked. *Game Settings > Audio > My music*: *With the game's songs* (default), *Only my music*, *Off*. Interactive Mode is the game's own area and race music, without them. Names come from the MP3 tags, else from the file name (`Artist - Song.mp3`). Loud songs are brought down to the game's level. The game remembers the songs it knows in `music-list.txt`.

**Skater shadow** (Game Settings > Vita system): your skater and board cast a shadow on the ground, ramps and objects near them (*On* by default). It costs a little drawing time and about half a megabyte of graphics memory; turn it off if a place feels slower. Other skaters, pedestrians and cars have none.

**Physics** (Game Settings > World): *Fast* (default) solves the board and body with 25 constraint iterations, *Retail* with the game's 50. Retail is the exact retail behaviour (the wheels settle a little less and the pop is about 1 cm higher) but its slowest ticks do not fit the Vita's 60 Hz budget, so the game can slow down in places. Both are checked bit for bit against the reference.

**Board sounds** (Game Settings > Vita system): *Retail* (default) plays the game's own board sounds from `sound.pak` (vita-bake audio): about 50 MB of memory, with the game's own packs read from the memory card to make room; with `ambience.pak` and `world.pak` also uploaded it plays the world around you too (the ambience of each area with its transitions, local sounds near equipment, trees and crowds, and the reverb of the place you are in), streamed from the card. *Synth* plays the light procedural sounds instead, and they are what plays when `sound.pak` is missing. The retail sounds load a few seconds after launch (or at once when chosen); back to Synth mutes them, and their memory is freed at the next launch.

**Stick calibration:** the raw and converted stick positions, the magnitude reached in each of 32 directions (every direction should reach OK, converted magnitude 0.95 or more), the touch zones, the Xbox buttons being sent and the tricks recognized. Start goes back.

## Replay editor (P1)

Tap **Select** while skating (or pause menu > Replay Editor) to watch the last minute. The retail replay editor's controls, in the Xbox layout the game uses (see the table above):

| Xbox 360 | Vita | Instant replay | Edit timeline |
|---|---|---|---|
| RB | rear touch, right half | play / pause | play / pause |
| LT / RT | L / R | wind back / forward | wind back / forward (inside the In and Out points) |
| D-pad left / right | D-pad | skip to the start / end | skip to the previous / next marker (In and Out points when none) |
| D-pad down / up | D-pad | | place a clip marker / remove the marker or camera key under the playhead |
| LB + left / right stick | rear touch left + stick | | drag the In / Out point |
| right stick / left stick | sticks | orbit the camera / zoom | |
| A | Cross | Edit timeline | Edit clip (camera key: edit it) |
| X | Square | Take Photo (`ux0:data/SKATEVITA/photos/`) | Take Photo |
| B | Circle | Finished: Upload Video (not on the Vita), Save Replay (`ux0:data/SKATEVITA/replays/`), Exit | Finished |
| L3 | front touch, left half | hide the editor | hide the editor |
| Start | Start | help | help |

**Edit clip** (one clip: between two markers): Game, Follow, Tripod and Free cameras, their Advanced versions (each Commit sets a camera key; the camera blends between keys), Speed (5 settings, 3 is normal) and Shake (Off to High). Camera screens: right stick rotates, left stick moves in and out, D-pad up/down moves up and down (or the aim on the skater), left/right zooms; A commits, B goes back. On the timeline each clip shows in its camera's colour (Game yellow, Follow blue, Tripod grey, Free violet). Saved replays open from the pause menu (Replay Editor), their park loading first.

## HUD

Top left: the current trick (with Fakie / Switch / Nollie in front), then the sequence score with its multiplier and CLEAN or SKETCHY. Top right: the line score and its timer bar. Bottom left: the session total.
