# Example: `ayumi-live-256` (*Ayumi-chan Monogatari Jissyaban*)

This directory contains only the engine configuration ([ALICE.CFG](ALICE.CFG)) and build guide. **No game files, CGs, scripts, fonts, or audio tracks are included.**

## Required User-Supplied Files

From a legally owned copy of *Ayumi-chan Monogatari Jissyaban* (FM-TOWNS, 1995):

- `ADISK.DAT`, `ACG3.DAT`–`JCG3.DAT`, `ACG4.DAT`–`JCG4.DAT`, `VERSION.ALS` (22 data files)
- Optional FM BGM: `AMUS.DAT` (pre-rendered via externally compiled `tools/amus2wav` into Tracks `02..09`)
- Optional CD-DA tracks: Disc Track 2 and Track 3 ripped as OGG/WAV (placed as Tracks `10..11`)

## Build Steps

1. **Generate bitmap font** (a crisp Japanese Gothic TTF/TTC such as `MTLc3m.ttf` or `BIZ-UDGothicR.ttc` is recommended; `gen_font16.py` uses `anchor="la"`, `full_thresh=122`, `half_thresh=112`):
   ```powershell
   python ..\..\tools\gen_font16.py `
     --out FONT16.BIN `
     --font <path/to/MTLc3m.ttf>
   ```

2. **Stage ISO-9660 data and audio tracks** (all staged files stay ignored by `.gitignore`):
   ```powershell
   python ..\..\tools\pack_alice_game.py `
     --game-dir <path/to/extracted/game> `
     --cfg ALICE.CFG `
     --font FONT16.BIN `
     --amus2wav <optional/path/to/amus2wav.exe> `
     --cd-out cd_stage `
     --audio-out audio_stage `
     --extra-audio-ogg <optional/track02.ogg> <optional/track03.ogg>
   ```

3. **Build and run the Sega Saturn `.bin`/`.cue` image** from the repo root:
   ```powershell
   .\build.ps1 -Game ayumi-live-256 -SdkRoot <path/to/segasaturn-rust> -Run
   ```

## `ALICE.CFG` Notes

- `y254_platform = 3`: reports FM-TOWNS platform to script command `Y 254`.
- `ayumi_menu_fix = true`: preserves menu backing buffer (`p5 = 1` in `B 1`).
- `allow_480i = true`: enables dynamic switching between `640×448i` (`Y:400`) and `640×480i` (`Y:480`) via `Y 232,1`.
- `preload_cg = auto`: auto-detects a 1 MB / 4 MB Extended RAM Cartridge, preloads `ADISK.DAT`, skips `>3 MiB` CG archives, and uses the RAM Cart as a large CG LRU cache (`build.ps1 -Run` / `build.sh --run` pass `-ss.cart extram4`).
- `bup_prefix = AYUMI`: Saturn Backup RAM save identifier.
- `bgm_track_base = 2`: maps music page 1..N to CD-DA tracks 2..(N+1).
