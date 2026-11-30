#!/usr/bin/env python3
"""Regenerate the three original Cavern Lantern sheets with Pillow."""

from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent

INK = "#0A1420"
SLATE = "#243247"
STONE = "#34465C"
BEVEL = "#516981"
FACET = "#426078"
FILL = "#161C2AE6"
WHITE = "#F0F6FCFF"
MUTED = "#94A3B8FF"
LUMITE = "#C084FCFF"
GOLD = "#FBBF24FF"
MINT = "#34D399FF"


def sprite(size, fill=(0, 0, 0, 0)):
    image = Image.new("RGBA", size, fill)
    return image, ImageDraw.Draw(image)


def save_sheet(name, size, frames):
    sheet = Image.new("RGBA", size)
    for position, frame in frames:
        sheet.paste(frame, position)
    sheet.save(OUT / name)


def miner(helmet_offset, lean, rear_boot, front_boot, jump=False):
    image, draw = sprite((16, 32))
    head = 5 + lean
    hip_y = 18 + helmet_offset

    # Far leg first, then the near boot and the light-facing trouser leg.
    rx, ry = rear_boot
    fx, fy = front_boot
    draw.line([(6, hip_y), (rx, ry - 1)], INK, width=4)
    draw.line([(6, hip_y), (rx, ry - 1)], "#107371", width=2)
    draw.rectangle((rx - 1, ry - 1, rx + 2, ry), fill=INK)
    draw.line([(8, hip_y), (fx, fy - 1)], INK, width=4)
    draw.line([(8, hip_y), (fx, fy - 1)], "#28AAA6", width=2)
    draw.rectangle((fx - 1, fy - 1, fx + 2, fy), fill=INK)
    draw.line((fx, fy - 1, fx + 1, fy - 1), fill="#88DDCB")

    draw.rectangle((2 + lean, 12 + helmet_offset, 5 + lean, hip_y), fill=INK)
    draw.line((3 + lean, 14 + helmet_offset, 3 + lean, hip_y - 1), fill="#386A76")
    draw.polygon([(5, 12 + helmet_offset), (10 + lean, 12 + helmet_offset),
                  (11 + lean, 15 + helmet_offset), (10, hip_y + 1), (5, hip_y + 1),
                  (4, 16 + helmet_offset)], fill=INK)
    draw.rectangle((5, 14 + helmet_offset, 9, hip_y), fill="#27A6AD")
    draw.line((6, 14 + helmet_offset, 6, hip_y - 1), fill="#ADF5DD")
    draw.line((6, hip_y, 9, hip_y), fill="#135366")

    # The hand lantern follows the raised arm in the airborne pose.
    lamp_y = (12 if jump else 16) + helmet_offset
    draw.line([(8, 15 + helmet_offset), (12, lamp_y)], INK, width=3)
    draw.point((10, lamp_y), fill="#8ADDCC")
    draw.rectangle((11, lamp_y - 1, 14, lamp_y + 2), fill=INK)
    draw.rectangle((12, lamp_y, 13, lamp_y + 1), fill=GOLD)
    draw.point((12, lamp_y), fill="#FFF0A0")

    draw.polygon([(head + 1, 7 + helmet_offset), (head + 5, 7 + helmet_offset),
                  (head + 7, 9 + helmet_offset), (head + 7, 12 + helmet_offset),
                  (head + 5, 14 + helmet_offset), (head + 1, 14 + helmet_offset),
                  (head - 1, 12 + helmet_offset), (head - 1, 9 + helmet_offset)], fill=INK)
    draw.rectangle((head, 10 + helmet_offset, head + 6, 11 + helmet_offset), fill="#44CFC0")
    draw.rectangle((head + 1, 8 + helmet_offset, head + 5, 9 + helmet_offset), fill=WHITE)
    draw.line((head + 2, 8 + helmet_offset, head + 4, 8 + helmet_offset), fill="#B7FFEC")
    draw.rectangle((head + 2, 12 + helmet_offset, head + 5, 13 + helmet_offset), fill="#23707E")
    draw.point((head + 5, 12 + helmet_offset), fill=WHITE)
    draw.point((head + 6, 10 + helmet_offset), fill=GOLD)
    return image


def rock(profile):
    image, draw = sprite((16, 16), SLATE)
    draw.polygon([(0, 4), (5, 1), (10, 3), (15, 1), (15, 6), (11, 9),
                  (5, 8), (1, 11), (0, 9)], fill=STONE)
    draw.polygon([(2, 12), (7, 9), (11, 11), (15, 9), (15, 13), (11, 15),
                  (6, 15), (5, 13), (0, 15)], fill="#2D3D54")
    draw.line([(2, 9), (5, 7), (8, 7), (10, 9), (13, 9)], fill="#1B293B")
    draw.line([(3, 13), (6, 11), (9, 11)], fill=FACET)
    draw.line((10, 5, 13, 5), fill=FACET)
    draw.point((11, 12), fill="#5A6784")

    if profile in ("corner", "edge"):
        draw.polygon([(0, 0), (15, 0), (15, 3), (12, 4), (8, 3), (6, 3),
                      (3, 5), (0, 4)], fill=FACET)
        draw.line([(0, 1), (4, 1), (6, 0), (10, 0), (12, 1), (15, 1)], fill=BEVEL)
        draw.line((7, 1, 10, 1), fill="#73839A")
    if profile == "corner":
        draw.polygon([(0, 0), (3, 0), (4, 4), (3, 7), (4, 11), (2, 15), (0, 15)], fill=FACET)
        draw.line([(1, 1), (1, 5), (0, 7), (0, 12), (1, 14), (1, 15)], fill=BEVEL)
        draw.point((1, 1), fill=MUTED)
    if profile == "concave":
        draw.polygon([(0, 0), (6, 0), (4, 2), (2, 3), (1, 6), (0, 7)], fill=FACET)
        draw.line([(0, 4), (1, 2), (3, 1), (5, 0)], fill=BEVEL)
        draw.point((1, 1), fill="#73839A")
    if profile == "ore":
        draw.polygon([(3, 11), (4, 6), (8, 3), (12, 7), (11, 11), (7, 13)], fill="#241C47")
        draw.polygon([(5, 7), (8, 4), (10, 7), (8, 11), (6, 11)], fill=LUMITE)
        draw.line([(6, 7), (8, 5), (9, 6)], fill="#E6C6FF")
        draw.point((12, 9), fill="#996BD7")
        draw.point((3, 5), fill="#7656A6")
    return image


def back_brick():
    image, draw = sprite((16, 16), "#10192A")
    for left, top, right, bottom in [(0, 1, 6, 6), (8, 1, 15, 6),
                                      (0, 8, 2, 14), (4, 8, 11, 14), (13, 8, 15, 14)]:
        draw.rectangle((left, top, right, bottom), fill="#202C42")
        draw.line((left, top, right, top), fill="#2C3950")
        draw.line((left, bottom, right, bottom), fill="#182438")
    draw.line((1, 3, 3, 3), fill="#25344A")
    draw.line((6, 10, 9, 10), fill="#26354E")
    draw.point((13, 4), fill="#3A425A")
    return image


def crystal():
    image, draw = sprite((16, 16))
    draw.polygon([(2, 11), (3, 6), (5, 4), (6, 5), (8, 1), (12, 4),
                  (12, 7), (14, 8), (13, 12), (8, 15), (5, 14)], fill=INK)
    draw.polygon([(4, 12), (4, 7), (5, 6), (7, 9), (8, 13)], fill="#835CE3")
    draw.polygon([(7, 6), (8, 2), (11, 5), (11, 8), (8, 13)], fill=LUMITE)
    draw.polygon([(8, 3), (9, 5), (8, 9), (7, 6)], fill="#F1D9FF")
    draw.polygon([(10, 10), (12, 8), (13, 9), (12, 12), (8, 14)], fill="#7B4ECC")
    draw.point((12, 9), fill="#DBB9FF")
    draw.point((2, 3), fill=LUMITE)
    draw.point((14, 4), fill=WHITE)
    return image


def torch(lean):
    image, draw = sprite((16, 16))
    draw.polygon([(6, 7), (10, 7), (9, 14), (6, 15), (5, 13)], fill=INK)
    draw.line((8, 8, 7, 13), fill="#845334", width=2)
    draw.line((6, 10, 9, 10), fill="#F0AA5E")
    draw.polygon([(5, 7), (4, 5), (5, 3), (6, 5), (8 + lean, 0), (10, 3),
                  (11, 2), (11, 5), (10, 8), (7, 9)], fill="#A04539")
    draw.polygon([(6, 7), (5, 5), (7, 6), (8 + lean, 2), (10, 5), (9, 8)], fill=GOLD)
    draw.polygon([(7, 7), (8, 5), (9, 6), (8, 8)], fill="#FFF2AC")
    draw.point((12 - lean, 1 + lean), fill=GOLD)
    return image


def portal(phase):
    image, draw = sprite((16, 32))
    outline = [(1, 12), (2, 8), (6, 4), (9, 4), (13, 8), (14, 12),
               (14, 26), (15, 28), (15, 29), (0, 29), (0, 28), (1, 26)]
    draw.polygon(outline, fill=INK)
    draw.polygon([(2, 12), (3, 8), (6, 5), (9, 5), (12, 8), (13, 12),
                  (13, 27), (14, 28), (1, 28), (2, 27)], fill="#304256")
    aperture = [(4, 13), (5, 10), (7, 8), (8, 8), (10, 10),
                (11, 13), (11, 26), (4, 26)]
    draw.polygon(aperture, fill="#173E4866", outline="#238D7D")
    draw.line([(4, 14), (4, 12), (5, 10), (7, 8), (8, 8), (10, 10),
               (11, 12), (11, 15)], fill=MINT)
    draw.line((3, 27, 12, 27), fill=BEVEL)
    draw.line((6, 6, 9, 6), fill="#547786")
    orbit = [(7, 8), (10, 10), (11, 17), (11, 24), (8, 26), (4, 24), (4, 17), (5, 10)]
    for offset, color in [(0, WHITE), (2, MINT), (4, "#9BF5DB"), (6, MINT)]:
        draw.point(orbit[(phase + offset) % len(orbit)], fill=color)
    draw.line([(6 + phase, 21), (8 + phase, 19), (7 + phase, 17)], fill="#34D399A0")
    return image


def ui_plate(slot):
    image, draw = sprite((24, 24))
    rim = "#647895" if slot else "#7D93AE"
    draw.polygon([(0, 3), (3, 0), (20, 0), (23, 3), (23, 20),
                  (20, 23), (3, 23), (0, 20)], fill=FILL, outline="#0D1422")
    draw.line([(1, 20), (1, 3), (3, 1), (20, 1), (22, 3), (22, 20),
               (20, 22), (3, 22), (1, 20)], fill=rim)
    draw.line((4, 2, 19, 2), fill="#39465D")
    draw.line((4, 21, 19, 21), fill="#252F44")
    for x in (3, 20):
        draw.point((x, 3), fill=MUTED if slot else WHITE)
        draw.point((x, 20), fill="#7485A0")
    return image


def main():
    poses = [
        (0, 0, (5, 24), (8, 24)),
        (1, 0, (5, 24), (8, 24)),
        (0, 1, (3, 24), (10, 24)),
        (1, 1, (7, 22), (7, 24)),
        (0, 1, (10, 24), (4, 24)),
        (-1, 1, (4, 21), (10, 22), True),
    ]
    save_sheet("HeroSheet.png", (96, 32), [((i * 16, 0), miner(*pose)) for i, pose in enumerate(poses)])
    tiles = [rock(profile) for profile in ("corner", "edge", "concave", "inside")]
    tiles.extend([back_brick(), rock("ore")])
    save_sheet("CavernTiles.png", (96, 16), [((i * 16, 0), tile) for i, tile in enumerate(tiles)])
    save_sheet("PropsAndUi.png", (128, 32), [
        ((0, 8), crystal()), ((16, 8), torch(0)), ((32, 8), torch(1)),
        ((48, 0), portal(0)), ((64, 0), portal(1)),
        ((80, 4), ui_plate(False)), ((104, 4), ui_plate(True)),
    ])


if __name__ == "__main__":
    main()
