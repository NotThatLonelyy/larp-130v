# larp-b390 portable

larp (cnf-larp-arc-b580 v4.1, GPL-3.0) plus the larp-b390 changes, for Intel Arc iGPUs (B390, 130V/140V).
One folder holds everything: program, shader cache, pipeline cache, saves, settings, logs and temp files.
You need your own Xbox Series dump of GTA VI. No game files are included.

## Use
1. Download `larp-b390-portable-<version>.zip` from Releases and unzip it anywhere (not under Program Files).
2. Optional but recommended: put `larp-b390-addons.zip` (separate download) beside `Play.cmd`. The first start unpacks it.
3. Double-click `Play.cmd`. The first run asks for your game folder (the one with `game_scarlett_master.exe`) and builds shaders, which is slow. If it crashes the first time, start it again.

Move or back up the folder and everything goes with it. Delete `cache\` to reset shaders; `data\` holds your saves and settings.
Not kept in the folder: Intel's own driver shader cache (Windows manages it).

## What Play.cmd does
- Sets `LARP_CACHE_DIR`, `LARP_DATA_DIR`, `TEMP` and `TMP` to folders beside it.
- Detects the GPU and RAM. Arc 130V/140V: XeSS frame generation 2x from the start. Under 24 GB RAM: streamed textures one level coarser and a 128 MB unused-mip cache.
- Turns on the b390 safe changes (narrowed barriers, async compute, intro skipped, pipeline wait 8 ms). Direct feed, scoped mesh rest and size-based list cuts stay off.
- Loads OptiScaler as `bin\dxgi.dll` for the run only and removes it afterwards (also after a crash).
- Keeps the 10 newest logs in `logs\`; `logs\play-latest.log` is the last run.

Change anything in `test-env.txt` (one `NAME=VALUE` per line, remove the `#`). `NO_OPTISCALER=1` falls back to plain XeSS.

## Keys
F10 or L3+R3: settings menu (Picture > XeSS frame generation). Insert: OptiScaler menu (set the upscaler preset to Performance on weak iGPUs). F9: counters.

## Release (maintainers)
Push a tag such as `v1.0.0`. `.github/workflows/release.yml` builds `larp.exe` and the shaders on Windows, adds the checksum-checked cnf v4.1 base and the launchers, and attaches the zip to the release. Upload the add-ons zip by hand:
`gh release upload v1.0.0 larp-b390-addons.zip`
(OptiScaler, nitec's XMX upscaler and Intel's XeSS files keep their owners' terms, and the add-ons zip is too big for the repository.)

## Source
`larp-src/` is cnf v4.1 plus the four b390 commits (`patches/`). Changes are listed in `CHANGES-b390.txt`.
