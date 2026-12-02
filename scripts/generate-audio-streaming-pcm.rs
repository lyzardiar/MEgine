//! Standalone, generation-only PCM synthesis from audio-streaming.md §5.

use std::{env, f64::consts::{PI, TAU}, io::{self, BufWriter, Write}};

const RATE: f64 = 48_000.0;
const SHORT: usize = 24_000;
const LONG: usize = 3_072_000;

fn main() -> io::Result<()> {
    let mut output = BufWriter::new(io::stdout().lock());
    match env::args().nth(1).as_deref() {
        Some("short") => {
            for n in 0..SHORT {
                let p = n as f64 / SHORT as f64;
                let left = TAU * 121.0 * p;
                let right = TAU * 182.0 * p;
                let samples = [
                    0.45 * left.sin() - 0.05 * (3.0 * left).sin(),
                    -0.50 * (PI * p).sin().powi(2) * (0.90 * right.cos() + 0.10 * (3.0 * right).cos()),
                ];
                for sample in samples {
                    let quantized = (sample * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
                    output.write_all(&quantized.to_le_bytes())?;
                }
            }
        }
        Some("long") => {
            for n in 0..LONG {
                let t = n as f64 / RATE;
                let phase = TAU * n as f64 / LONG as f64;
                let edge = n.min(LONG - n).min(SHORT);
                let window = (PI * edge as f64 / RATE).sin().powi(2);
                let common = (TAU * 110.0 * t).cos();
                let high = (TAU * 330.0 * t).cos();
                let left = (0.90 - 0.10 * (4.0 * phase).cos())
                    * (0.50 * common + 0.30 * (TAU * 165.0 * t).cos() + 0.20 * high);
                let right = (0.90 + 0.10 * (6.0 * phase).sin())
                    * (0.45 * common + 0.35 * (TAU * 247.5 * t).cos() + 0.20 * high);
                for sample in [left, right] {
                    output.write_all(&((std::f64::consts::FRAC_1_SQRT_2 * window * sample) as f32).to_le_bytes())?;
                }
            }
        }
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected short or long")),
    }
    output.flush()
}
