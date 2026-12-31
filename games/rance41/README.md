# Example: `rance41` (*Rance 4.1 ~Save the Medicine Plant!~*)

This directory contains only the engine configuration ([ALICE.CFG](ALICE.CFG)) and build guide. **No game files, CGs, scripts, fonts, or audio tracks are included.**

## Supported Editions

- **Japanese** (`ADISK.DAT` CRC32 `0xa43fb4b6`): keep `english = false`
- **English Fan Translation 2.0** (`ADISK.DAT` CRC32 `0xc39ca9e6`): set `english = true` (`SysEng` quoted ASCII strings and `"Back"` menu label; `draw_hankaku` still follows script `Y 240` commands)

## Required User-Supplied Files

From a legally owned copy of *Rance 4.1*:

- `ADISK.DAT`, `ACG.DAT` (and any additional `.DAT` archives such as `AG00.DAT`, `GAIJI.DAT`, `B*.DAT`, etc.)
- **Audio option A — FM `AMUS.DAT` (default)**: keep `use_cd_audio_map = false` and pass `--amus2wav <path/to/amus2wav.exe>` (or `--pre-rendered-bgm-dir`) so pre-rendered FM tracks map 1:1 to `bgm_track_base + (song - 1)`.
- **Audio option B — Original CD-DA tracks**: set `use_cd_audio_map = true` and pass `--playlist <path/to/playlist.txt>` so script `Z 100+x, y` remaps songs to Saturn CD-DA tracks (`cdda_track_base + (y - 1)`).

## Build Steps

1. **Generate bitmap font**:
   ```powershell
   python ..\..\tools\gen_font16.py `
     --out FONT16.BIN `
     --font <path/to/MTLc3m.ttf>
   ```

2. **Stage ISO-9660 data and audio tracks** (ignored by `.gitignore`):
   ```powershell
   # Option A: FM AMUS.DAT pre-rendered to WAV
   python ..\..\tools\pack_alice_game.py `
     --game-dir <path/to/rance41> `
     --cfg ALICE.CFG `
     --font FONT16.BIN `
     --amus2wav <path/to/amus2wav.exe> `
     --cd-out cd_stage `
     --audio-out audio_stage

   # Option B: Original CD-DA tracks via system3-sdl2 playlist.txt
   python ..\..\tools\pack_alice_game.py `
     --game-dir <path/to/rance41> `
     --cfg ALICE.CFG `
     --font FONT16.BIN `
     --playlist <path/to/playlist.txt> `
     --cd-out cd_stage `
     --audio-out audio_stage
   ```

3. **Build and run the Sega Saturn `.bin`/`.cue` image** from the repo root:
   ```powershell
   .\build.ps1 -Game rance41 -SdkRoot <path/to/segasaturn-rust> -Run
   ```

## `ALICE.CFG` Notes

- `pms_preserve_banks = 1`: preserves PMS8 palette banks `0` and `15` (required for Rance 4.1 / 4.2 UI & text colors).
- `u_transp_28_to_12 = true`: remaps `U` command transparent index `28 -> 12`.
- `verb_obj_file = AG00.DAT`: loads verb/object menu captions when present.
- `allow_480i = false`: keeps `640×448i` (`Y:400`) mode.
- `bup_prefix = RANCE41`: Saturn Backup RAM save prefix (stores full `V` variable/string stacks via `ASV4`).
