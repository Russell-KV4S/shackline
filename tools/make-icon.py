"""Draws Shackline's mark into the Windows program icon. Needs Pillow.

The same shape is painted on screen by `Mark` in app/lib/theme.dart.

    python tools/make-icon.py
"""
import os

from PIL import Image, ImageDraw

BLUE, WHITE, ORANGE = (27, 87, 150, 255), (255, 255, 255, 255), (240, 164, 60, 255)
BIG = 1024


def stroke(draw, points, colour, width):
    draw.line(points, fill=colour, width=width, joint="curve")
    for x, y in (points[0], points[-1]):
        draw.ellipse([x - width / 2, y - width / 2, x + width / 2, y + width / 2], fill=colour)


def mark():
    image = Image.new("RGBA", (BIG, BIG), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    s = BIG
    draw.rounded_rectangle([0, 0, s - 1, s - 1], radius=s * 0.22, fill=BLUE)
    width = round(s * 0.09)
    stroke(draw, [(s * 0.18, s * 0.45), (s * 0.50, s * 0.19), (s * 0.82, s * 0.45)], WHITE, width)
    for x, half in ((0.32, 0.07), (0.50, 0.15), (0.68, 0.07)):
        stroke(draw, [(s * x, s * (0.66 - half)), (s * x, s * (0.66 + half))], ORANGE, width)
    return image


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    target = os.path.join(here, "..", "app", "windows", "runner", "resources", "app_icon.ico")
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    mark().resize((256, 256), Image.LANCZOS).save(target, sizes=[(n, n) for n in sizes])
    print("wrote", os.path.normpath(target))
