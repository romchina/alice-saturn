"""Generate universal Shift-JIS 16x16 / 8x16 bitmap font (FONT16.BIN) for alice-saturn."""

import argparse
import struct
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

DEFAULT_FONTS = [
    "fonts/MTLc3m.ttf",
    "fonts/VL-Gothic-Regular.ttf",
    r"C:\Windows\Fonts\BIZ-UDGothicR.ttc",
    r"C:\Windows\Fonts\YuGothM.ttc",
    r"C:\Windows\Fonts\msgothic.ttc",
    "/usr/share/fonts/truetype/vlgothic/VL-Gothic-Regular.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/takao-gothic/TakaoGothic.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
]


def load_font(font_path: str | None) -> tuple[ImageFont.FreeTypeFont, str]:
    candidates = [font_path] if font_path else DEFAULT_FONTS
    for c in candidates:
        if c and Path(c).is_file():
            return ImageFont.truetype(c, 16), c
    raise FileNotFoundError(
        f"No suitable Japanese Gothic font found. Pass --font <path/to/font.ttf|ttc>. Checked: {candidates}"
    )


def render_glyph(font: ImageFont.FreeTypeFont, ch: str, w: int, h: int, thresh: int) -> bytes:
    img = Image.new("L", (w, h), 0)
    draw = ImageDraw.Draw(img)
    # anchor="la" preserves baseline alignment for prolonged marks, punctuation, and small kana.
    draw.text((0, 0), ch, fill=255, font=font, anchor="la")
    px = img.load()
    row_bytes = w // 8
    out = bytearray(row_bytes * h)
    for y in range(h):
        for bx in range(row_bytes):
            bits = 0
            for i in range(8):
                if px[bx * 8 + i, y] >= thresh:
                    bits |= 0x80 >> i
            out[y * row_bytes + bx] = bits
    return bytes(out)


def sjis_from_kuten(ku: int, ten: int) -> bytes:
    j1 = ku + 0x20
    j2 = ten + 0x20
    if j1 % 2 == 1:
        s1 = (j1 + 1) // 2 + 0x70
        s2 = j2 + 0x1F
        if s2 >= 0x7F:
            s2 += 1
    else:
        s1 = j1 // 2 + 0x70
        s2 = j2 + 0x7E
    if s1 > 0x9F:
        s1 += 0x40
    return bytes([s1, s2])


def print_ascii_glyph(name: str, data: bytes, w: int) -> None:
    print(f"--- {name} ---")
    row_bytes = w // 8
    for y in range(len(data) // row_bytes):
        line = ""
        for bx in range(row_bytes):
            b = data[y * row_bytes + bx]
            for i in range(8):
                line += "#" if (b & (0x80 >> i)) else "."
        print(line)


def generate(out_path: Path, font_path: str | None = None, full_thresh: int = 122, half_thresh: int = 112) -> None:
    font, chosen = load_font(font_path)
    print(f"Using font: {chosen} (full_thresh={full_thresh}, half_thresh={half_thresh})")

    # 1. Half-width glyphs: 256 entries x 16 bytes (8x16)
    half_glyphs = bytearray()
    for code in range(256):
        ch = None
        if 0x20 <= code <= 0x7E or 0xA1 <= code <= 0xDF:
            try:
                ch = bytes([code]).decode("cp932")
            except UnicodeDecodeError:
                ch = None
        if ch and ch != " ":
            half_glyphs.extend(render_glyph(font, ch, 8, 16, thresh=half_thresh))
        else:
            half_glyphs.extend(bytes(16))

    # 2. Full-width JIS X 0208 glyphs (rows 1..84) + 94x94 kuten index table
    kuten_index = [0xFFFF] * (94 * 94)
    full_glyphs = bytearray()
    full_count = 0
    preview: dict[str, bytes] = {}
    sample_chars = {"あ", "物", "語", "２"}

    for ku in range(1, 85):
        for ten in range(1, 95):
            raw = sjis_from_kuten(ku, ten)
            try:
                ch = raw.decode("cp932")
            except UnicodeDecodeError:
                continue
            if len(ch) != 1:
                continue
            g = render_glyph(font, ch, 16, 16, thresh=full_thresh)
            kuten_index[(ku - 1) * 94 + (ten - 1)] = full_count
            full_glyphs.extend(g)
            full_count += 1
            if ch in sample_chars:
                preview[ch] = g

    half_off = 20
    ku_table_off = half_off + len(half_glyphs)
    ku_bytes = struct.pack(f">{len(kuten_index)}H", *kuten_index)
    full_off = ku_table_off + len(ku_bytes)

    header = struct.pack(
        ">4sHHIII",
        b"AF16",
        256,
        full_count,
        ku_table_off,
        half_off,
        full_off,
    )
    assert len(header) == 20

    out_path.parent.mkdir(parents=True, exist_ok=True)
    blob = header + bytes(half_glyphs) + ku_bytes + bytes(full_glyphs)
    out_path.write_bytes(blob)

    print(
        f"Wrote {out_path} ({len(blob):,} bytes): "
        f"half=256 (4096B), kuten=94x94 ({len(ku_bytes)}B), full={full_count} ({len(full_glyphs)}B)"
    )
    for ch in ("あ", "物", "語", "２"):
        if ch in preview:
            print_ascii_glyph(ch, preview[ch], 16)


def main() -> None:
    ap = argparse.ArgumentParser(
        description="Generate universal Shift-JIS 16x16 / 8x16 bitmap font (FONT16.BIN) for alice-saturn."
    )
    ap.add_argument("out_pos", nargs="?", help="Output FONT16.BIN path (positional compatibility).")
    ap.add_argument("font_pos", nargs="?", help="Source TTF/TTC font path (positional compatibility).")
    ap.add_argument("--out", type=Path, help="Output FONT16.BIN path.")
    ap.add_argument("--font", type=str, default=None, help="Source Japanese Gothic TTF/TTC font path.")
    ap.add_argument("--full-thresh", type=int, default=122, help="16x16 threshold (0..255, default: 122).")
    ap.add_argument("--half-thresh", type=int, default=112, help="8x16 threshold (0..255, default: 112).")
    args = ap.parse_args()

    out = args.out or (Path(args.out_pos) if args.out_pos else Path("FONT16.BIN"))
    font_path = args.font or args.font_pos
    generate(out, font_path, full_thresh=args.full_thresh, half_thresh=args.half_thresh)


if __name__ == "__main__":
    main()
