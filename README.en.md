# alice-saturn

[中文](README.md) | **English**

A universal **AliceSoft System 1–3 engine for Sega Saturn** written in pure Rust (`#![no_std]` + `alloc`) on top of [`romchina/segasaturn-rust`](https://github.com/romchina/segasaturn-rust) (`rustc_codegen_gcc`).

Four verified configuration examples spanning **System 1–3** are included (all sharing the exact same `0.BIN` engine binary):

- **System 1**: *Abunai Tengu Densetsu* (`games/tengu`, PC-98 16-color multi-disk `GL3`)
- **System 2**: *Super D.P.S. - Kaizoku Kagyou* (`games/sdps-kaizoku`, FM-TOWNS 256-color `PMS8` + 5-track multi-disk FM CD-DA with zero dropouts)
- **System 3**: *Ayumi-chan Monogatari Jissyaban* (`games/ayumi-live-256`)
- **System 3**: *Rance 4.1 ~Save the Medicine Plant!~* (`games/rance41`, verified on FM-TOWNS 18-track CD-DA with zero dropouts on a 4 MB Extended RAM Cartridge)

`games/rance42` is also included. **This repository contains NO copyrighted game data, scripts, CGs, fonts, BIOS files, or audio tracks.** Users must supply legally owned original game files to build runnable disc images.

## Key Features

- **Hi-Res 256-color RGB888 Output**: VDP2 `1024×512` 8bpp bitmap + **CRAM Mode 2 (RGB888)**, defaulting to `640×448i` (`Y:400` centered with 24px vertical borders) with dynamic `640×480i` switching via `Y 232,1`.
- **LWRAM-Safe Blitting**: Dual `640×480` framebuffers and `FONT16.BIN` reside in Low WRAM and flush dirty rectangles to VDP2 VRAM via **CPU-DMAC Ch1** (avoiding SCU DMA lockups on real Saturn hardware).
- **Streaming DRI & Smart RAM Caching**: Single-seek streaming `.DAT` reader (`cdfs::DirCache` + `read_range`) with automatic **1 MB / 4 MB Extended RAM Cartridge** detection (`yaul::mm::extram`). In `preload_cg = auto` mode (default), scripts and high-density CG archive disks preload into RAM with a `NOW LOADING...` bar to eliminate CD-DA dropouts and seek stutters, falling back seamlessly to a multi-tier LRU cache on stock 2 MB Saturn consoles. Includes pure-Rust **PMS8 (256-color)**, **VSP (16-color)**, **VSP2L (8-color line-doubled)**, and **GL3** decoders.
- **Full Japanese Bitmap Font & Text Pipeline**: `AF16` (`8×16` + `16×16`) font format with Shift-JIS decoding, `GAIJI.DAT` user-defined glyphs, AliceSoft single-byte ANK-to-Zenkaku hiragana/symbol mapping (`ank_to_zenkaku_kuten`), `Y 240` half-width ASCII switching, `SysEng` quoted strings (`'...'` / `"..."` + `REV` marker), and nearest-neighbor scaling for `24/32/48/64` pt text.
- **Multi-Track CD-DA Audio**: Track 01 `MODE1/2352` + Tracks 02..99 Red Book `AUDIO`, with `Z 100+x, y` dynamic track mapping and `use_cd_audio_map` toggle (supporting both pre-rendered FM and original CD-DA), automatically saving/resuming playback FAD across CD data reads.
- **Saves & Input**: Saturn BIOS Backup RAM (`BUP`) save slots (`ASV4` with RPG `V` variable/string stacks and window state; backwards-compatible with `ASV3`) + global state with SMPC RTC timestamps, standard digital pad and Saturn Shuttle Mouse support.
- **Data-Driven Configuration**: Per-game behavior lives in `ALICE.CFG` on the disc root. Compiled HWRAM footprint is ~**143.6 KiB** (`text=144996, data=1040, bss=1028`), with all four verified titles sharing the exact same `0.BIN` executable.

## Repository Layout

```text
Cargo.toml                    # Rust workspace (alice-sys3 + alice-saturn)
crates/alice-sys3/            # Reusable AliceSoft System 1-3 engine crate (#![no_std] + alloc)
  src/vm/{sys1,sys2}.rs       # System 1 / System 2 opcode handlers, branch skippers & paginated verb menus
  src/cg/vsp2l.rs             # 8-color line-doubled VSP2L decoder (Little Vampire)
apps/alice-saturn/            # Saturn executable entrypoint (saturn_main + panic diagnostic screen)
games/tengu/                  # Abunai Tengu Densetsu example config (System 1, config & guide only)
games/sdps-kaizoku/           # Super D.P.S. Kaizoku Kagyou example config (System 2, config & guide only)
games/ayumi-live-256/         # Example config only (ALICE.CFG + asset prep guide)
games/rance41/                # Rance 4.1 example config (JP / EN 2.0, config & guide only)
games/rance42/                # Rance 4.2 example config (JP / EN 2.0, config & guide only)
tools/gen_font16.py           # Portable Shift-JIS 8x16/16x16 AF16 bitmap font generator
tools/pack_alice_game.py      # Universal ISO-9660 staging & CD-DA WAV packager
tools/amus2wav.cpp            # Optional host-side FM BGM -> WAV wrapper (build externally with ymfm/mako)
build.ps1 / build.sh          # Cross-platform Docker build & BIN/CUE mastering scripts
```

## Compatibility

- **Ready via `ALICE.CFG`**:
  - **System 3.0**: Standard ADV / RPG titles (e.g., *Ayumi-chan Monogatari* CD / Live-256, *Rance 4.1* & *Rance 4.2* JP and English 2.0 `SysEng` — with `AG00.DAT` verb/object captions, `GAIJI.DAT`, PMS palette bank preservation, and `U 28->12` transparency remap built in).
  - **System 1 / System 2 pure-script ADVs**: Full `vm/sys1.rs`, `vm/sys2.rs`, and `cg/vsp2l.rs` support (`sys_ver = 1` / `2`, optional `cg_format = auto|gl3|vsp|vsp2l|pms`), covering *D.P.S.* / *Super D.P.S.*, *Intruder*, *Little Vampire*, *Crescent Moon Girl*, *Abunai Tengu Densetsu*, *Abunai Bunkasai Zen'ya*, *Fukei-san VX*, *Dr. STOP!*, *Prostudent G (FD)*, *Ayumi-chan (FD/PROTO)*, and *Alice no Yakata I/II*.
- **Small engine patches needed**: System 3 title-specific overrides (*Toushin Toshi II*, *Gakuen King*) or short PCM voice effects via `yaul::scsp`.
- **Not supported**: Original System 1/2 RPGs with native PC-98 battle/dungeon binaries (*Rance 1–4*, *DALK*, *Toushin Toshi* — also unsupported in PC `system3-sdl2`; use System 3.5 remakes), and System 3.5 / 3.9 / System 4.x (`.ALD`/`.AIN` VM architecture).

## Quick Start

### Prerequisites
1. [`romchina/segasaturn-rust`](https://github.com/romchina/segasaturn-rust) with the `segasaturn-rust-toolchain:latest` Docker image.
2. Python 3 + Pillow (for `gen_font16.py`), and optionally `ffmpeg` (for OGG/WAV CD-DA conversion).
3. [Mednafen](https://mednafen.github.io/) with a legally obtained Japanese Saturn BIOS (or real Saturn + ODE / flash cart).

### Build the Verified Examples (`tengu` / `sdps-kaizoku` / `ayumi-live-256` / `rance41`)

See [games/tengu/README.md](games/tengu/README.md), [games/sdps-kaizoku/README.md](games/sdps-kaizoku/README.md), [games/ayumi-live-256/README.md](games/ayumi-live-256/README.md), and [games/rance41/README.md](games/rance41/README.md) (plus [games/rance42/README.md](games/rance42/README.md)) for asset preparation details. Example with `ayumi-live-256`:

```powershell
# 1. Generate FONT16.BIN (use a clean Japanese Gothic font such as MTLc3m.ttf or BIZ-UDGothicR.ttc)
python tools/gen_font16.py --out games/ayumi-live-256/FONT16.BIN --font <path/to/jp-font.ttf>

# 2. Stage .DAT archives, ALICE.CFG, FONT16.BIN, and CD-DA WAVs
python tools/pack_alice_game.py `
  --game-dir <path/to/your/game/files> `
  --cfg games/ayumi-live-256/ALICE.CFG `
  --font games/ayumi-live-256/FONT16.BIN `
  --cd-out games/ayumi-live-256/cd_stage `
  --audio-out games/ayumi-live-256/audio_stage `
  --extra-audio-ogg <optional original audio tracks...>

# 3. Compile and master out/<game>.{elf,iso,bin,cue}
.\build.ps1 -Game tengu -SdkRoot <path/to/segasaturn-rust> -Run
.\build.ps1 -Game sdps-kaizoku -SdkRoot <path/to/segasaturn-rust> -Run
.\build.ps1 -Game ayumi-live-256 -SdkRoot <path/to/segasaturn-rust> -Run
.\build.ps1 -Game rance41 -SdkRoot <path/to/segasaturn-rust> -Run
```

Linux / macOS:

```bash
./build.sh --game tengu --sdk <path/to/segasaturn-rust> --run
./build.sh --game sdps-kaizoku --sdk <path/to/segasaturn-rust> --run
./build.sh --game ayumi-live-256 --sdk <path/to/segasaturn-rust> --run
./build.sh --game rance41 --sdk <path/to/segasaturn-rust> --run
```

> Both `build.ps1 -Run` and `build.sh --run` pass `-ss.cart extram4 -ss.xscale 2 -ss.yscale 2` to Mednafen: the 4 MB Extended RAM Cartridge enables `preload_cg = auto` for dropout-free CD-DA playback, and 2× scaling avoids 1× nearest-neighbor horizontal column drops on Hi-Res `640×448i`. If using a 1× window, pass `-ss.videoip 1` or `-ss.correct_aspect 0`.

## Porting Another AliceSoft Game

1. Create `games/<game-id>/ALICE.CFG` (keys: `sys_ver`, `game_id`, `title`, `scenario_file`, `default_cg_file`, `verb_obj_file`, `cg_format` [`auto|gl3|vsp|vsp2l|pms`], `y254_platform`, `pms_preserve_banks`, `u_transp_28_to_12`, `english`, `ayumi_menu_fix`, `allow_480i`, `preload_cg`, `bup_prefix`, `bgm_track_base`, `cdda_track_base`, `use_cd_audio_map`, optional `track_N = T`, `is_yakata3_fd`, `is_ningyo`).
2. Generate `FONT16.BIN` and run `tools/pack_alice_game.py` (supports `--amus2wav`, `--pre-rendered-bgm-dir`, or `--playlist playlist.txt`; all staged filenames must be ISO-9660 Level 1 uppercase 8.3).
3. Optional: compile `tools/amus2wav.cpp` externally against `system3-sdl2` / `AliceHub`'s `makofm.cpp`, `mako_ymfm.cpp`, and `ymfm` sources to pre-render multi-disk `[A-Z]MUS.DAT` (`AMUS`/`BMUS`/`CMUS`...) FM music in order into 44.1 kHz WAV tracks (excluding `*MUS.DAT` from ISO data staging), or supply your own WAVs via `--pre-rendered-bgm-dir`. When `audio_stage/` contains no `.wav` files, `build.ps1` / `build.sh` automatically masters a data-only disc without CD-DA audio tracks.
4. Run `.\build.ps1 -Game <game-id>` or `./build.sh --game <game-id>`.

## License & Disclaimer

- Source code is licensed under the [MIT License](LICENSE) (Copyright (c) 2026 romchina).
- Built on [`romchina/segasaturn-rust`](https://github.com/romchina/segasaturn-rust) (MIT) with reference to [`yaul-org/libyaul`](https://github.com/yaul-org/libyaul) (MIT).
- Opcode semantics and the optional host `tools/amus2wav.cpp` wrapper reference `system3-sdl2` / `AliceHub` (GPLv2) and `ymfm` (BSD-3-Clause); no upstream source files are bundled.
- No copyrighted game assets, fonts, BIOS files, or audio tracks are included in this repository.
