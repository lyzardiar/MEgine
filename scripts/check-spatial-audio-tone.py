#!/usr/bin/env python3
"""Check the committed spatial audio reference tone without the engine or generator."""

import hashlib
import json
import math
import wave
from pathlib import Path
from struct import unpack


def main():
    path = Path(__file__).resolve().parents[1] / 'assets/spatial-audio-mvp/audio/sfx_beacon_tone.wav'
    encoded = path.read_bytes()
    assert len(encoded) == 19244
    assert unpack('<4sI4s4sIHHIIHH4sI', encoded[:44]) == (
        b'RIFF', 19236, b'WAVE', b'fmt ', 16, 1, 1, 48000, 96000, 2, 16, b'data', 19200,
    )
    with wave.open(str(path), 'rb') as wav:
        channels, sample_bytes, sample_rate, frames, compression, _ = wav.getparams()
        assert (channels, sample_bytes, sample_rate, frames, compression) == (1, 2, 48000, 9600, 'NONE')
        samples = unpack(f'<{frames}h', wav.readframes(frames))

    period = samples[:64]
    assert samples == period * 150
    key_samples = {0: 0, 8: 11585, 16: 16384, 32: 0, 48: -16384, 63: -1606}
    assert all(period[index] == value for index, value in key_samples.items())
    assert all(abs(value - 16384 * math.sin(math.tau * index / 64)) <= 0.5 for index, value in enumerate(period))
    rising_crossings = [index for index in range(1, frames) if samples[index - 1] < 0 <= samples[index]]
    assert rising_crossings == list(range(64, frames, 64))
    frequency = sample_rate / (rising_crossings[1] - rising_crossings[0])
    peak = max(map(abs, samples)) / 32768
    rms = math.sqrt(sum(sample * sample for sample in period) / len(period)) / 32768
    window = samples[512:768]
    assert window == period * 4 and peak == 0.5 and frequency == 750 and abs(rms - 0.35355226) < 1e-8
    print(json.dumps(dict(channels=channels, sample_rate=sample_rate, sample_bits=8 * sample_bytes,
        frames=frames, frequency_hz=frequency, peak=peak, rms=rms, key_samples=key_samples,
        bytes=len(encoded), sha256=hashlib.sha256(encoded).hexdigest())))


if __name__ == '__main__':
    main()
