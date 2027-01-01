# Example: `sdps-kaizoku` (*Super D.P.S. - うれしたのし海賊稼業*)

This directory contains only the engine configuration ([ALICE.CFG](ALICE.CFG)) and build guide. **No game files, CGs, scripts, fonts, or audio tracks are included.**

## Required User-Supplied Files

From the FM-TOWNS freeware release of *Super D.P.S.*:

- Disk 1 (System): `ADISK.DAT`, `ACG.DAT`, `AMUS.DAT`, `AG00.DAT`, `VERSION.ALS`
- Disk 3 (Kaizoku Kagyou A): `BDISK.DAT`, `BCG.DAT`, `BMUS.DAT`
- Disk 4 (Kaizoku Kagyou B): `CCG.DAT`

## Build Steps

1. **Generate bitmap font** (or reuse `FONT16.BIN` from another example):
   ```powershell
   python ..\..\tools\gen_font16.py --out FONT16.BIN --font <path/to/jp-font.ttf>
   ```

2. **Stage ISO-9660 data and FM CD-DA WAV tracks** (`AMUS.DAT` songs 1–2 -> Tracks 02–03, `BMUS.DAT` songs 11–13 -> Tracks 04–06):
   ```powershell
   python ..\..\tools\pack_alice_game.py `
     --game-dir <path/to/sdps_kaizoku> `
     --cfg ALICE.CFG `
     --font FONT16.BIN `
     --amus2wav ..\..\tools\amus2wav.exe `
     --cd-out cd_stage `
     --audio-out audio_stage
   ```

3. **Build and run the Sega Saturn `.bin`/`.cue` image** from the repo root:
   ```powershell
   .\build.ps1 -Game sdps-kaizoku -SdkRoot <path/to/segasaturn-rust> -Run
   ```
