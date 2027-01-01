# alice-saturn

**中文** | [English](README.en.md)

基于 [`romchina/segasaturn-rust`](https://github.com/romchina/segasaturn-rust)（纯 Rust `#![no_std]` + `alloc`，`rustc_codegen_gcc`）构建的 **AliceSoft System 1–3 世嘉土星（Sega Saturn）通用游戏引擎**。

本仓库包含 **4 个覆盖 System 1–3 全世代的已验证参考配置示例**（全部共用同一个 `0.BIN` 引擎二进制）：

- **System 1**：《あぶないてんぐ伝説》（`games/tengu`，PC-98 `GL3` 16 色多盘）
- **System 2**：《Super D.P.S. - うれしたのし海賊稼業》（`games/sdps-kaizoku`，FM-TOWNS `PMS8` 256 色 + 5 轨多盘 FM CD-DA 零断音验证通过）
- **System 3**：《あゆみちゃん物語 実写版》（`games/ayumi-live-256`）
- **System 3**：《ランス 4.1 〜お薬工場を救え！〜》（`games/rance41`，FM-TOWNS 18 轨 CD-DA + 4 MB 扩展 RAM 卡零断音验证通过）

另附《ランス 4.2》（`games/rance42`）配置。**不包含任何受版权保护的游戏数据、脚本、CG、字体、BIOS 或音频文件**；用户需自行提供合法拥有的原版游戏文件进行打包构建。

## 核心特性

- **原汁原味 Hi-Res 256 色输出**：VDP2 `1024×512` 8bpp 位图 + **CRAM Mode 2（RGB888）**，默认 `640×448i`（`Y:400` 居中上下黑边 24px），支持 `Y 232,1` 动态切换 `640×480i`。
- **LWRAM 安全高速刷屏**：双 `640×480` 帧缓冲与 `FONT16.BIN` 驻留 Low WRAM，脏矩形通过 **CPU-DMAC Ch1** 写入 VDP2 VRAM（规避实机 SCU DMA 访问 LWRAM 锁死问题）。
- **流式 DRI 与智能 RAM 缓存**：单次寻道流式读取 `.DAT` 档案（基于 `cdfs::DirCache` + `read_range`），启动自动探测 **1 MB / 4 MB 扩展 RAM 卡带**（`yaul::mm::extram`，默认 `preload_cg = auto` 优先将脚本与高密度 CG 分盘预加载至 RAM 并显示 `NOW LOADING...` 进度条，彻底消除 CD-DA 断音与读盘卡顿）；无扩展卡时自动退回多级 LRU 缓存。内置纯 Rust **PMS8（256 色）/ VSP（16 色）/ VSP2L（8 色倍行）/ GL3** 解码器。
- **完整日文字库与文本兼容**：`AF16` 点阵格式（`8×16` + `16×16`），完整支持 Shift-JIS、`GAIJI.DAT` 自定义外字、`ank_to_zenkaku_kuten` 单字节压缩平假名/全角转换、`Y 240` 半角 ASCII 切换、`SysEng` 引号字符串（`'...'` / `"..."` 及 `REV` 标记），以及 `24/32/48/64` 号最近邻缩放。
- **多音轨 CD-DA 音频**：`audio.rs` 配合红皮书多音轨封盘（Track 01 `MODE1/2352` + Track 02..99 `AUDIO`），支持 `Z 100+x, y` 动态曲目映射与 `use_cd_audio_map` 开关（兼容预渲染 FM 与原版 CD-DA），在 CD 读盘前后自动保存/恢复播放 FAD。
- **存档与外设**：支持 Saturn BIOS Backup RAM（`BUP`）存档（`ASV4` 格式，含 RPG `V` 变量/字符串栈与窗口状态，向下兼容 `ASV3`）与 SMPC RTC 时间戳，支持手柄与 Saturn Shuttle Mouse。
- **轻量数据驱动**：所有游戏差异通过光盘根目录 `ALICE.CFG` 配置；编译后 HWRAM 占用约 **143.6 KiB**（`text=144996, data=1040, bss=1028`），上述 4 款已验证游戏共用同一个 `0.BIN` 可执行文件。

## 目录结构

```text
Cargo.toml                    # Rust workspace（alice-sys3 + alice-saturn）
crates/alice-sys3/            # 通用 AliceSoft System 1-3 引擎库（#![no_std] + alloc）
  src/config.rs               # ALICE.CFG 解析
  src/dri.rs                  # 流式 DRI .DAT 读取器
  src/scenario.rs             # 脚本页加载与调用栈
  src/vm.rs                   # NACT 虚拟机分发（含 System 3 指令、cali 表达式与菜单防抖）
  src/vm/{sys1,sys2}.rs       # System 1 / System 2 指令、条件块跳过、分页动词菜单与作品特化分支
  src/ags.rs                  # AGS 窗口/文字/调色板/淡入淡出与 VDP2 刷新
  src/cg/{pms,vsp,vsp2l,gl3}.rs # PMS8 / VSP / VSP2L / GL3 解码器
  src/font.rs                 # AF16 位图字体与 Shift-JIS/全角映射
  src/audio.rs                # CD-DA 管理与读盘 FAD 续播
  src/input.rs                # 手柄 + 鼠标输入映射
  src/save.rs                 # BIOS BUP 存档与 RTC
apps/alice-saturn/            # 可执行入口（saturn_main + panic 红屏诊断）
games/tengu/                  # あぶないてんぐ伝説示例配置（System 1，仅配置与文档）
games/sdps-kaizoku/           # Super D.P.S. 海賊稼業示例配置（System 2，仅配置与文档）
games/ayumi-live-256/         # 示例游戏配置（仅含 ALICE.CFG 与说明文档）
games/rance41/                # 兰斯 4.1 示例配置（日版 / 英文 2.0，仅配置与文档）
games/rance42/                # 兰斯 4.2 示例配置（日版 / 英文 2.0，仅配置与文档）
tools/gen_font16.py           # 通用 Shift-JIS 8x16/16x16 点阵字库生成器（AF16）
tools/pack_alice_game.py      # 通用光盘资源暂存与音轨打包脚本
tools/amus2wav.cpp            # 可选宿主机 FM BGM 转 WAV 包装器（需自行提供 ymfm/mako 源码编译）
build.ps1 / build.sh          # 跨平台 Docker 构建与 BIN/CUE 打包脚本
```

## 兼容性范围

- **开箱即用 / 只需配置 `ALICE.CFG`**：
  - **System 3.0**：标准 ADV / RPG 作品（例如 *あゆみちゃん物語* CD/256色实写版、*ランス 4.1* / *ランス 4.2* 日版及英文 2.0 `SysEng` 版等，均已内置 `AG00.DAT` 动词/名词表、`GAIJI.DAT` 外字、PMS 调色板保留区与 `U 28->12` 透明色重映射）。
  - **System 1 / System 2 纯脚本 ADV**：已补齐 `vm/sys1.rs`、`vm/sys2.rs` 与 `cg/vsp2l.rs`（设 `sys_ver = 1` 或 `sys_ver = 2`，可选 `cg_format = auto|gl3|vsp|vsp2l|pms`），涵盖 *D.P.S.* / *Super D.P.S.*、*Intruder*、*Little Vampire*、*クレセントムーンがぁる*、*あぶないてんぐ伝説*、*あぶない文化祭前夜*、*婦警さんＶＸ*、*Dr. STOP!*、*Prostudent G (FD)*、*あゆみちゃん物語 (FD/PROTO)*、*ALICEの館 I/II* 等。
- **需少量特化补丁**：System 3 专属覆盖指令（*闘神都市II*、*学園KING*）或短语音 PCM（需接入 `yaul::scsp`）作品。
- **不适用**：混用 PC-98 原生战斗/迷宫汇编的 System 1/2 原版 RPG（*Rance 1–4*、*DALK*、*闘神都市*，PC 端同样仅支持其 System 3.5 重制版）以及 System 3.5 / 3.9 / System 4.x（`.ALD`/`.AIN` 架构）。

## 快速开始

### 前置依赖
1. 克隆并准备好底层 SDK：[`romchina/segasaturn-rust`](https://github.com/romchina/segasaturn-rust)（需包含 Docker 工具链镜像 `segasaturn-rust-toolchain:latest`，详见该仓库说明）。
2. Python 3 + Pillow（用于 `tools/gen_font16.py`），以及可选的 `ffmpeg`（用于转换 OGG/WAV CD-DA 音轨）。
3. [Mednafen](https://mednafen.github.io/)（配备合法获取的日版 Saturn BIOS）或其他支持多音轨 `.bin`/`.cue` 的模拟器 / 实机烧录卡。

### 以已验证示例构建（`tengu` / `sdps-kaizoku` / `ayumi-live-256` / `rance41`）

完整资产准备步骤见 [games/tengu/README.md](games/tengu/README.md)、[games/sdps-kaizoku/README.md](games/sdps-kaizoku/README.md)、[games/ayumi-live-256/README.md](games/ayumi-live-256/README.md) 与 [games/rance41/README.md](games/rance41/README.md)（另附 [games/rance42/README.md](games/rance42/README.md)）。以 `ayumi-live-256` 为例：

```powershell
# 1. 生成 FONT16.BIN（建议配合日文等宽黑体，如 MTLc3m.ttf 或 BIZ-UDGothicR.ttc）
python tools/gen_font16.py --out games/ayumi-live-256/FONT16.BIN --font <日文字体路径>

# 2. 暂存 .DAT、ALICE.CFG、FONT16.BIN 及 CD-DA WAV 音轨
python tools/pack_alice_game.py `
  --game-dir <你的原版游戏目录> `
  --cfg games/ayumi-live-256/ALICE.CFG `
  --font games/ayumi-live-256/FONT16.BIN `
  --cd-out games/ayumi-live-256/cd_stage `
  --audio-out games/ayumi-live-256/audio_stage `
  --extra-audio-ogg <可选原版音轨...>

# 3. 构建并封盘为 out/<game>.{elf,iso,bin,cue}
# 自动查找 ../segasaturn-rust、../../segasaturn-rust 或 $env:SATURN_SDK_ROOT
.\build.ps1 -Game tengu -SdkRoot <path/to/segasaturn-rust> -Run
.\build.ps1 -Game sdps-kaizoku -SdkRoot <path/to/segasaturn-rust> -Run
.\build.ps1 -Game ayumi-live-256 -SdkRoot <path/to/segasaturn-rust> -Run
.\build.ps1 -Game rance41 -SdkRoot <path/to/segasaturn-rust> -Run
```

Linux / macOS：

```bash
./build.sh --game tengu --sdk <path/to/segasaturn-rust> --run
./build.sh --game sdps-kaizoku --sdk <path/to/segasaturn-rust> --run
./build.sh --game ayumi-live-256 --sdk <path/to/segasaturn-rust> --run
./build.sh --game rance41 --sdk <path/to/segasaturn-rust> --run
```

> `build.ps1 -Run` 与 `build.sh --run` 已默认传入 `-ss.cart extram4 -ss.xscale 2 -ss.yscale 2`：4 MB 扩展 RAM 卡可实现 `preload_cg = auto` 预加载与零断音 CD-DA 播放，2× 缩放可避免 1× 窗口对 Hi-Res `640×448i` 进行最近邻水平抽列压缩。若必须使用 1× 窗口，可使用本仓库默认的 `anchor="la"` / `thresh=122` 生成饱满点阵，或加上 `-ss.videoip 1` / `-ss.correct_aspect 0`。

## 移植其他 AliceSoft 游戏

1. 在 `games/<game-id>/` 下创建 `ALICE.CFG`：
   ```ini
   sys_ver = 3                 # 1 / 2 / 3
   game_id = my_alice_game
   title = My Alice Game
   scenario_file = ADISK.DAT
   default_cg_file = ACG.DAT
   verb_obj_file = AG00.DAT    # 可选动词/名词表（Rance 4.1/4.2 等）
   cg_format = auto            # auto|gl3|vsp|vsp2l|pms
   y254_platform = 3           # 0=PC-98, 3=FM-TOWNS（按脚本分支需求）
   pms_preserve_banks = 0      # 0=全部应用, 1=保留 0/15（Rance 4.1/4.2/走り女2）, 2=U 命令保留 0..1/14..15（夢幻泡影）
   u_transp_28_to_12 = false   # Rance 4.1/4.2 设为 true（U 透明色 28 -> 12）
   english = false             # SysEng 英文补丁版设为 true（返回菜单显示 Back）
   ayumi_menu_fix = false      # 仅 Ayumi CD/Live 开启
   allow_480i = true           # 允许 Y 232,1 动态切换 640x480i
   preload_cg = auto           # 扩展 RAM 卡预加载：off / auto（默认，跳过 >3 MiB 单盘）/ always
   bup_prefix = MYGAME         # Saturn BUP 存档名前缀（最多 7 个大写字母/数字）
   bgm_track_base = 2          # 首个 BGM 音轨号（>= 2）
   cdda_track_base = 2         # Z 100+x,1 对应的物理 CD-DA 音轨号（>= 2）
   use_cd_audio_map = true     # true=启用 CD-DA Z 101..199 映射；false=预渲染 FM 1:1 顺序播放
   # 可选：显式指定第 N 首曲目对应的音轨号
   # track_1 = 2
   ```
2. 使用 `tools/gen_font16.py` 与 `tools/pack_alice_game.py`（支持 `--amus2wav`、`--pre-rendered-bgm-dir` 或 `--playlist playlist.txt`；注意 ISO-9660 Level 1 文件名须为大写 8.3）打包至 `games/<game-id>/cd_stage/` 与 `audio_stage/`。
3. 如需把多盘 `[A-Z]MUS.DAT`（`AMUS`/`BMUS`/`CMUS`...）预渲染为 CD-DA WAV，可结合外部合法获取的 `AliceHub`/`system3-sdl2` 的 `makofm.cpp`、`mako_ymfm.cpp` 与 `ymfm` 源码编译 `tools/amus2wav.cpp`，再传给 `--amus2wav`（脚本会按盘序自动渲染并排除光盘数据区内的 `*MUS.DAT`）；也可直接用 `--pre-rendered-bgm-dir` 导入现成 WAV。当 `audio_stage/` 中不含 `.wav` 文件时，`build.ps1` / `build.sh` 会自动以纯数据盘方式封盘（省略 CD-DA 音轨）。
4. 运行 `.\build.ps1 -Game <game-id>` 或 `./build.sh --game <game-id>` 生成可启动 `.bin`/`.cue`。

## 致谢与许可

- 本项目源码采用 [MIT License](LICENSE) 开源（Copyright (c) 2026 romchina）。
- 底层依赖 [`romchina/segasaturn-rust`](https://github.com/romchina/segasaturn-rust)（MIT），并参考 [`yaul-org/libyaul`](https://github.com/yaul-org/libyaul)（MIT）。
- 字节码语义与可选宿主机 `tools/amus2wav.cpp` 封装参考了 `system3-sdl2` / `AliceHub`（GPLv2）与 `ymfm`（BSD-3-Clause），本仓库未包含任何上述上游源码。
- **版权声明**：本仓库不含任何商业游戏数据、CG、脚本、音频、字体或主机 BIOS。请仅用于合法拥有的正版软件研究与个人保存。
