"""Universal packager for AliceSoft System 1-3 games targeting alice-saturn."""

import argparse
import re
import shutil
import subprocess
from pathlib import Path

VALID_8_3 = re.compile(r"^[A-Z0-9_]{1,8}(\.[A-Z0-9_]{1,3})?$")


def copy_if_8_3(src: Path, dst_dir: Path) -> None:
    name = src.name.upper()
    if not VALID_8_3.match(name):
        raise ValueError(f"Filename not ISO-9660 Level 1 (8.3 uppercase) compatible: {src.name}")
    shutil.copy2(src, dst_dir / name)


def main() -> None:
    ap = argparse.ArgumentParser(
        description="Stage AliceSoft System 1-3 .DAT files, FONT16.BIN, ALICE.CFG, and CD-DA WAV tracks."
    )
    ap.add_argument("--game-dir", required=True, type=Path, help="Directory containing legally owned game .DAT files.")
    ap.add_argument("--cfg", required=True, type=Path, help="Path to ALICE.CFG for the target game.")
    ap.add_argument("--font", required=True, type=Path, help="Path to generated FONT16.BIN.")
    ap.add_argument("--cd-out", required=True, type=Path, help="Output directory for ISO-9660 root files.")
    ap.add_argument("--audio-out", required=True, type=Path, help="Output directory for 44.1kHz 16-bit stereo WAV tracks.")
    ap.add_argument("--amus2wav", type=Path, default=None, help="Optional path to compiled amus2wav executable.")
    ap.add_argument("--pre-rendered-bgm-dir", type=Path, default=None, help="Optional directory of pre-rendered WAV BGM tracks.")
    ap.add_argument("--bgm-track-base", type=int, default=2, help="First CD-DA track number (default: 2).")
    ap.add_argument(
        "--playlist",
        type=Path,
        default=None,
        help="Optional system3-sdl2 playlist.txt; converts listed tracks (skipping line 0 data track) and skips AMUS.DAT rendering.",
    )
    ap.add_argument("--extra-audio-ogg", nargs="*", type=Path, default=[], help="Extra original CD-DA OGG/WAV tracks.")
    args = ap.parse_args()

    if args.cd_out.exists():
        shutil.rmtree(args.cd_out)
    if args.audio_out.exists():
        shutil.rmtree(args.audio_out)
    args.cd_out.mkdir(parents=True, exist_ok=True)
    args.audio_out.mkdir(parents=True, exist_ok=True)

    # 1. Stage ALICE.CFG and FONT16.BIN
    copy_if_8_3(args.cfg, args.cd_out)
    if args.cfg.name.upper() != "ALICE.CFG":
        (args.cd_out / args.cfg.name.upper()).rename(args.cd_out / "ALICE.CFG")
    shutil.copy2(args.font, args.cd_out / "FONT16.BIN")

    # 2. Stage game .DAT files (exclude AMUS.DAT — rendered to CD-DA WAVs)
    dat_count = 0
    for f in sorted(args.game_dir.iterdir()):
        if not f.is_file():
            continue
        up = f.name.upper()
        if up.endswith(".DAT") and not re.match(r"^[A-Z]MUS\.DAT$", up):
            copy_if_8_3(f, args.cd_out)
            dat_count += 1
        elif up == "VERSION.ALS":
            copy_if_8_3(f, args.cd_out)
    print(f"Staged {dat_count} .DAT files + ALICE.CFG + FONT16.BIN -> {args.cd_out}")

    # 3. Stage BGM WAV tracks: playlist.txt CD-DA tracks, pre-rendered dir, or AMUS.DAT via amus2wav
    next_track = args.bgm_track_base
    if args.playlist and args.playlist.is_file():
        lines = args.playlist.read_text(encoding="utf-8", errors="ignore").splitlines()
        playlist_tracks = []
        # Skip line 0 (Track 1 data track placeholder in system3-sdl2 playlist.txt).
        for raw_line in lines[1:]:
            entry = raw_line.strip()
            if not entry or entry.startswith("#"):
                continue
            cand = Path(entry.replace("\\", "/"))
            if not cand.is_absolute():
                rel_to_playlist = args.playlist.parent / cand
                cand = rel_to_playlist if rel_to_playlist.is_file() else (args.game_dir / cand)
            if not cand.is_file():
                raise FileNotFoundError(f"Playlist audio file not found: {cand} (from entry {entry!r})")
            playlist_tracks.append(cand)
        for i, src_audio in enumerate(playlist_tracks, start=1):
            out_wav = args.audio_out / f"{next_track:02d}_cdda{i:02d}.wav"
            subprocess.run(
                [
                    "ffmpeg", "-y", "-hide_banner", "-loglevel", "error",
                    "-i", str(src_audio),
                    "-ar", "44100", "-ac", "2", "-c:a", "pcm_s16le",
                    str(out_wav),
                ],
                check=True,
            )
            print(f"Converted playlist track {src_audio.name} -> {out_wav.name} ({out_wav.stat().st_size:,} bytes)")
            next_track += 1
    elif args.pre_rendered_bgm_dir and args.pre_rendered_bgm_dir.is_dir():
        wavs = sorted(args.pre_rendered_bgm_dir.glob("*.wav"))
        for wav in wavs:
            dst = args.audio_out / f"{next_track:02d}_bgm{next_track - args.bgm_track_base + 1:02d}.wav"
            shutil.copy2(wav, dst)
            print(f"Copied pre-rendered BGM {wav.name} -> {dst.name}")
            next_track += 1
    else:
        mus_files = [
            p for p in sorted(args.game_dir.iterdir())
            if p.is_file() and re.match(r"^[A-Z]MUS\.DAT$", p.name.upper())
        ]
        if mus_files and args.amus2wav and args.amus2wav.is_file():
            seq_idx = 1
            for mus_path in mus_files:
                tmp_dir = args.audio_out / f"_tmp_{mus_path.stem.lower()}"
                tmp_dir.mkdir(parents=True, exist_ok=True)
                res = subprocess.run(
                    [str(args.amus2wav), str(mus_path), str(tmp_dir), str(next_track)],
                    check=True,
                    text=True,
                    capture_output=True,
                )
                print(res.stdout.strip())
                for wav in sorted(tmp_dir.glob("*.wav")):
                    dst = args.audio_out / f"{next_track:02d}_bgm{seq_idx:02d}.wav"
                    shutil.move(str(wav), str(dst))
                    next_track += 1
                    seq_idx += 1
                shutil.rmtree(tmp_dir, ignore_errors=True)
        elif mus_files:
            print(
                "Note: *MUS.DAT found, but --amus2wav was not provided/missing; "
                "skipping FM BGM rendering (use --amus2wav or --pre-rendered-bgm-dir to add CD-DA BGM)."
            )

    # 4. Convert extra original CD-DA tracks (from OGG/WAV) via ffmpeg
    for i, ogg in enumerate(args.extra_audio_ogg, start=1):
        out_wav = args.audio_out / f"{next_track:02d}_cdda{i:02d}.wav"
        subprocess.run(
            [
                "ffmpeg", "-y", "-hide_banner", "-loglevel", "error",
                "-i", str(ogg),
                "-ar", "44100", "-ac", "2", "-c:a", "pcm_s16le",
                str(out_wav),
            ],
            check=True,
        )
        print(f"Converted {ogg.name} -> {out_wav.name} ({out_wav.stat().st_size:,} bytes)")
        next_track += 1


if __name__ == "__main__":
    main()
