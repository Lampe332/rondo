"""Renders every Lampion icon from the drawings in design/icon/.

Run from anywhere: python design/icon/make_icon.py [--web]
Needs Pillow and Node with the dev dependencies of apps/desktop (`npm ci` there): the Tauri CLI makes the
desktop set and rasterises the SVGs with resvg.

The drawings, all 1024 units: a glowing paper lantern whose lowest strip runs into the tail of a speech
bubble, on a petrol tile.
- lampion.svg                  the app icon, for 96 px and more: rounded tile, corners transparent
- lampion-48, -32, -24, -16    the same lantern with fewer and thicker lines, one cut per size (see cut())
- lampion-full-bleed.svg       the field to the edges (Apple's touch icon, the phone rounds it)
- lampion-maskable.svg         full bleed with the lantern inside the circle every mask keeps
- android-foreground, -background, -monochrome.svg   the layers of the adaptive icon (108 dp canvas)
- lampion-mono, -mono-white    one colour, for print and dark grounds; no file is made from them

What is made from them:
- Desktop (apps/desktop/src-tauri/icons/): `tauri icon` makes the full set from lampion.svg; only the files
  that already exist there are replaced. The smaller PNGs, every size in icon.ico and the 16 and 32 px
  entries of icon.icns come from the cut for their size.
- Android (apps/mobile): the adaptive icon with its themed (monochrome) layer, the legacy mipmaps for
  Android 7 (square and round) and the start page's logo: still (ui/lampion.svg) and swinging
  (ui/lampion-lit.svg; the page picks it by prefers-reduced-motion, because a picture inside <img> does
  not always see that setting).
- Web (apps/web/public): favicon.svg, favicon.ico, the manifest icons (192, 512, maskable 512) and Apple's
  touch icon. `--web` makes only these.
All file icons are still; only the start page's logo moves.
"""
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
MAIN = HERE / "lampion.svg"
ICONS = ROOT / "apps" / "desktop" / "src-tauri" / "icons"
WEB = ROOT / "apps" / "web" / "public"
MOBILE_UI = ROOT / "apps" / "mobile" / "ui"
RES = ROOT / "apps" / "mobile" / "src-tauri" / "gen" / "android" / "app" / "src" / "main" / "res"

ICO = [16, 20, 24, 32, 40, 48, 64, 128, 256]
FAVICON = [16, 32, 48]
# The entries of icon.icns below 48 px: is32 + s8mk (16 px picture and mask), il32 + l8mk (32 px) and
# ic11 (16 px at 2x, a 32 px PNG).
ICNS_CUTS = {16: {"is32", "s8mk"}, 32: {"il32", "l8mk", "ic11"}}
DENSITIES = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
LEGACY_DP, ADAPTIVE_DP = 48, 108

# The lantern swings from its cord (the BrandMark in apps/web/src/style.css has the same loop): transform
# only, and nothing moves with reduced motion.
LANTERN = '<rect x="519" y="0"'  # the cord: from here on the drawing is the lantern, before it the tile
SWAY = """<style>
    .sway { transform-origin: 526px 0; animation: sway 5s ease-in-out infinite; }
    @keyframes sway { 0%, 100% { transform: rotate(-1.6deg); } 50% { transform: rotate(1.6deg); } }
    @media (prefers-reduced-motion: reduce) { .sway { animation: none; } }
  </style>"""


# ---------- pictures ----------

def cut(size: int) -> Path:
    """The drawing for a picture of this many pixels."""
    if size >= 96:
        return MAIN
    return HERE / f"lampion-{48 if size >= 48 else 32 if size > 24 else 24 if size > 16 else 16}.svg"


def tauri_icon(src: Path, out: str, sizes=()):
    """`tauri icon` from apps/desktop: the full desktop set, or only PNGs of the given sizes."""
    args = ["npx", "tauri", "icon", str(src), "-o", out]
    for s in sizes:
        args += ["-p", str(s)]
    subprocess.run(args, cwd=ROOT / "apps" / "desktop", check=True, shell=True, capture_output=True)


def draw(src: Path, sizes) -> dict[int, Image.Image]:
    """{size: RGBA image} of one SVG, drawn by resvg straight from the vector at each size."""
    with tempfile.TemporaryDirectory() as tmp:
        tauri_icon(src, tmp, sizes)
        return {s: Image.open(Path(tmp) / f"{s}x{s}.png").convert("RGBA").copy() for s in sizes}


def app_icon(sizes) -> dict[int, Image.Image]:
    """{size: RGBA image} of the app icon, every size from its own cut."""
    groups: dict[Path, list[int]] = {}
    for s in sorted(set(sizes)):
        groups.setdefault(cut(s), []).append(s)
    return {s: img for src, some in groups.items() for s, img in draw(src, some).items()}


def circle(img: Image.Image) -> Image.Image:
    """A full-bleed picture inside a circle (the mask is drawn at 4x and scaled down for a soft edge)."""
    side = img.size[0] * 4
    mask = Image.new("L", (side, side), 0)
    ImageDraw.Draw(mask).ellipse((0, 0, side - 1, side - 1), fill=255)
    img = img.copy()
    img.putalpha(mask.resize(img.size, Image.LANCZOS))
    return img


def width(path: Path) -> int:
    with Image.open(path) as img:
        return img.size[0]


def lit(svg: str) -> str:
    """The app icon with the swinging lantern."""
    if svg.count(LANTERN) != 1 or "</title>" not in svg:
        raise SystemExit("make_icon: lampion.svg needs a <title> and the lantern's cord as its first shape after the tile")
    svg = svg.replace(LANTERN, '<g class="sway">' + LANTERN, 1).replace("</svg>", "</g></svg>", 1)
    return svg.replace("</title>", "</title>\n  " + SWAY, 1)


# ---------- files ----------

def note(path: Path, extra: str = ""):
    print(f"icon  {path.relative_to(ROOT).as_posix()}{extra}")


def save(img: Image.Image, path: Path):
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, optimize=True)
    note(path)


def save_ico(frames: dict[int, Image.Image], path: Path):
    big = frames[max(frames)]
    big.save(path, sizes=[(s, s) for s in frames], append_images=[frames[s] for s in frames if frames[s] is not big])
    note(path, f"  ({', '.join(str(s) for s in frames)} px)")


def write(path: Path, text: str):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")
    note(path)


# ---------- targets ----------

def icns_read(path: Path) -> dict[str, bytes]:
    """{type: data} of an .icns file (a header, then entries of type, length and data)."""
    raw = path.read_bytes()
    out, i = {}, 8
    while i < len(raw):
        size = int.from_bytes(raw[i + 4:i + 8], "big")
        out[raw[i:i + 4].decode("ascii")] = raw[i + 8:i + size]
        i += size
    return out


def icns_write(entries: dict[str, bytes], path: Path):
    """An .icns file with its entries in a fixed order (`tauri icon` writes them in a random one)."""
    body = b"".join(t.encode("ascii") + (len(d) + 8).to_bytes(4, "big") + d for t, d in sorted(entries.items()))
    path.write_bytes(b"icns" + (len(body) + 8).to_bytes(4, "big") + body)


def desktop():
    with tempfile.TemporaryDirectory() as tmp:
        tauri_icon(MAIN, tmp)
        for old in sorted(ICONS.iterdir()):
            new = Path(tmp) / old.name
            if new.is_file() and old.suffix != ".ico":
                shutil.copyfile(new, old)
                note(old)
    entries = icns_read(ICONS / "icon.icns")
    for size, types in ICNS_CUTS.items():
        with tempfile.TemporaryDirectory() as tmp:
            tauri_icon(cut(size), tmp)
            drawn = icns_read(Path(tmp) / "icon.icns")
        entries.update({t: drawn[t] for t in types})
    icns_write(entries, ICONS / "icon.icns")
    note(ICONS / "icon.icns", "  (16 and 32 px from their own cuts)")
    tiny = {p: s for p in sorted(ICONS.glob("*.png")) if cut(s := width(p)) != MAIN}
    drawn = app_icon([*tiny.values(), *ICO])
    for path, size in tiny.items():
        save(drawn[size], path)
    save_ico({s: drawn[s] for s in ICO}, ICONS / "icon.ico")


def android():
    full = {dpi: round(ADAPTIVE_DP * d) for dpi, d in DENSITIES.items()}
    legacy = {dpi: round(LEGACY_DP * d) for dpi, d in DENSITIES.items()}
    layers = {n: draw(HERE / f"android-{n}.svg", full.values()) for n in ("foreground", "background", "monochrome")}
    square = app_icon(legacy.values())
    field = draw(HERE / "lampion-maskable.svg", legacy.values())
    for dpi in DENSITIES:
        folder = RES / f"mipmap-{dpi}"
        save(layers["foreground"][full[dpi]], folder / "ic_launcher_foreground.png")
        save(layers["background"][full[dpi]].convert("RGB"), folder / "ic_launcher_background.png")
        save(layers["monochrome"][full[dpi]], folder / "ic_launcher_monochrome.png")
        save(square[legacy[dpi]], folder / "ic_launcher.png")
        save(circle(field[legacy[dpi]]), folder / "ic_launcher_round.png")
    write(RES / "mipmap-anydpi-v26" / "ic_launcher.xml",
          '<?xml version="1.0" encoding="utf-8"?>\n'
          "<!-- Made by design/icon/make_icon.py from design/icon/android-*.svg. -->\n"
          '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
          '    <background android:drawable="@mipmap/ic_launcher_background" />\n'
          '    <foreground android:drawable="@mipmap/ic_launcher_foreground" />\n'
          '    <monochrome android:drawable="@mipmap/ic_launcher_monochrome" />\n'
          "</adaptive-icon>\n")
    svg = MAIN.read_text(encoding="utf-8")
    write(MOBILE_UI / "lampion.svg", svg)
    write(MOBILE_UI / "lampion-lit.svg", lit(svg))


def web():
    write(WEB / "favicon.svg", cut(32).read_text(encoding="utf-8"))
    icons = WEB / "icons"
    drawn = app_icon([*FAVICON, 192, 512])
    save_ico({s: drawn[s] for s in FAVICON}, WEB / "favicon.ico")
    save(drawn[192], icons / "icon-192.png")
    save(drawn[512], icons / "icon-512.png")
    save(draw(HERE / "lampion-maskable.svg", [512])[512].convert("RGB"), icons / "icon-maskable-512.png")
    save(draw(HERE / "lampion-full-bleed.svg", [180])[180].convert("RGB"), icons / "apple-touch-icon.png")


def main():
    if "--web" not in sys.argv:
        desktop()
        android()
    web()


if __name__ == "__main__":
    main()
