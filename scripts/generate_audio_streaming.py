"""Generate the original §5 audio fixture. FFmpeg/libvorbis is required only here."""

import argparse
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import wave


ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/audio-streaming-mvp")
PROOF = Path("tmp/docs-artifacts/testing-batches/audio-streaming")
RATE = 48_000
WAV = PACK / "audio/sfx_pulse_loop.wav"
OGG = PACK / "audio/bgm_horizon_stream.ogg"
MAIN = PACK / "scenes/Main.mscene.ron"
SWITCH = PACK / "scenes/Switch.mscene.ron"


def ogg_pages(data):
    offset = 0
    while offset < len(data):
        if data[offset:offset + 5] != b"OggS\x00" or len(data) - offset < 27:
            raise ValueError(f"invalid Ogg page at byte {offset}")
        header_end = offset + 27 + data[offset + 26]
        end = header_end + sum(data[offset + 27:header_end])
        if header_end > len(data) or end > len(data):
            raise ValueError(f"truncated Ogg page at byte {offset}")
        yield offset, header_end, end
        offset = end


def ogg_crc(data):
    crc = 0
    for byte in data:
        crc ^= byte << 24
        for _ in range(8):
            crc = ((crc << 1) ^ (0x04C11DB7 if crc & 0x80000000 else 0)) & 0xffffffff
    return crc


def normalize_ogg(data, serial):
    """Fix the muxer's random serial and recalculate every page CRC."""
    data = bytearray(data)
    for start, _, end in ogg_pages(data):
        struct.pack_into("<II", data, start + 14, serial, struct.unpack_from("<I", data, start + 18)[0])
        struct.pack_into("<I", data, start + 22, 0)
        struct.pack_into("<I", data, start + 22, ogg_crc(data[start:end]))
    return data


def generate(encoder):
    proof = ROOT / PROOF
    proof.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="generate-", dir=proof) as temp:
        pcm = Path(temp) / "audio-fixture-pcm.exe"
        subprocess.run(["rustc", "--edition=2024", "-O", ROOT / "scripts/generate-audio-streaming-pcm.rs",
                        "-o", pcm], check=True)
        short = subprocess.check_output([pcm, "short"])
        if len(short) != 24_000 * 4:
            raise ValueError("unexpected short PCM length")
        encoded = Path(temp) / "stream.ogg"
        with subprocess.Popen([pcm, "long"], stdout=subprocess.PIPE) as synth:
            subprocess.run([encoder, "-nostdin", "-hide_banner", "-loglevel", "error",
                            "-f", "f32le", "-ar", str(RATE), "-ac", "2", "-i", "pipe:0",
                            "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact",
                            "-c:a", "libvorbis", "-q:a", "4", "-f", "ogg", encoded],
                           stdin=synth.stdout, check=True)
            if synth.wait() != 0:
                raise ValueError("long PCM synthesis failed")
        ogg = normalize_ogg(encoded.read_bytes(), 0x4D454155)
        for path in (WAV, OGG):
            (ROOT / path).parent.mkdir(parents=True, exist_ok=True)
        with wave.open(str(ROOT / WAV), "wb") as stream:
            stream.setparams((2, 2, RATE, 24_000, "NONE", "not compressed"))
            stream.writeframes(short)
        (ROOT / OGG).write_bytes(ogg)
    print(f"WAV {len(short) + 44} B, Ogg {len(ogg)} B")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--encoder", type=Path, default=shutil.which("ffmpeg"), help="FFmpeg with libvorbis")
    args = parser.parse_args()
    if args.encoder is None:
        parser.error("provide --encoder with an FFmpeg executable that supports libvorbis")
    generate(args.encoder)
