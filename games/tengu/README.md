# Example: `tengu` (*あぶないてんぐ伝説*)

This directory contains only the engine configuration ([ALICE.CFG](ALICE.CFG)) and build guide. **No game files, CGs, scripts, fonts, or audio tracks are included.**

## Required User-Supplied Files

From a legally owned copy (or AliceSoft's official PC-98 freeware release `tengu98.lzh`, converted from N88-BASIC 2HD `.D88` to DRI `.DAT` files, or the Win32 System 1 Union release):

- `ADISK.DAT`, `BDISK.DAT`, `CDISK.DAT` (84 scenario pages, ~249 KiB)
- `ACG.DAT`, `BCG.DAT`, `CCG.DAT` (144 16-color `GL3` CGs, ~2.52 MiB)
- `AG00.DAT` (25 verbs + 73 objects in Shift-JIS; converted from `ｶｵﾘ` + `ｶｵﾘ2` on PC-98)

> Note: The original 1990 PC-98 `ｱﾌﾞﾅｲ.MUS` uses an early pre-MAKO format not decoded by `system3-sdl2` or `amus2wav`. Supply optional WAV tracks via `--pre-rendered-bgm-dir` if BGM CD-DA tracks are desired.

## Build Steps

1. **Generate bitmap font** (or reuse `FONT16.BIN` from another example):
   ```powershell
   python ..\..\tools\gen_font16.py --out FONT16.BIN --font <path/to/jp-font.ttf>
   ```

2. **Stage ISO-9660 data**:
   ```powershell
   python ..\..\tools\pack_alice_game.py `
     --game-dir <path/to/Tengu-PC> `
     --cfg ALICE.CFG `
     --font FONT16.BIN `
     --cd-out cd_stage `
     --audio-out audio_stage
   ```

3. **Build and run the Sega Saturn `.bin`/`.cue` image** from the repo root:
   ```powershell
   .\build.ps1 -Game tengu -SdkRoot <path/to/segasaturn-rust> -Run
   ```
