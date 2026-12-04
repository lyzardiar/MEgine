#!/usr/bin/env python3
"""Deterministic stdlib-only PNG generator for assets/sprite-shape-2d/."""
import hashlib, pathlib, struct, zlib


def encode_png_rgba8(width: int, height: int, rgba: bytes) -> bytes:
    assert len(rgba) == width * height * 4
    def chunk(tag: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(tag + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", crc)
    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")


def generate_sprite_shape_textures(out_dir: pathlib.Path, include_sandbox_decoy: bool = False) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    dark, warm = bytes((92, 64, 51, 255)), bytes((140, 98, 57, 255))
    fill_png = encode_png_rgba8(16, 16, b"".join(
        dark if (((x // 8) + (y // 8)) & 1) == 0 else warm for y in range(16) for x in range(16)
    ))
    assert hashlib.sha256(fill_png).hexdigest() == "62ba4b0c79041c0b4c4f69dc4b886d6b9a0e48bb06d38bf971206bd5f4305407"
    (out_dir / "TerrainFill.png").write_bytes(fill_png)

    emerald, teal, soil = bytes((34, 197, 94, 255)), bytes((16, 185, 129, 255)), bytes((217, 119, 6, 255))
    edge_png = encode_png_rgba8(32, 16, b"".join(
        (emerald if x < 16 else teal) if y < 8 else soil for y in range(16) for x in range(32)
    ))
    assert hashlib.sha256(edge_png).hexdigest() == "58d00268e9d66219f4bbdee81ced629ea7e770c8a37c4383d4ab251e54600896"
    (out_dir / "GrassEdge.png").write_bytes(edge_png)

    if include_sandbox_decoy:
        decoy_png = encode_png_rgba8(64, 32, bytes((249, 115, 22, 255)) * (64 * 32))
        assert hashlib.sha256(decoy_png).hexdigest() == "25876c252c1b2e933d20df0296a3c921366f4e1be0e0eb07093f2a803c9c317d"
        (out_dir / "DecoyBanner.png").write_bytes(decoy_png)
