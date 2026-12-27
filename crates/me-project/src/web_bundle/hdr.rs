//! Lossless block predictor for prepared RGBA16F environment bytes in single-file Web exports.

pub const CODEC: &str = "hdr-rgba16f-delta";
const PIXEL_BYTES: usize = 8;
const BLOCK_BYTES: usize = 8192 * PIXEL_BYTES;

pub fn is_entry(path: &str) -> bool { path.ends_with(".environment.rgba16f") }

pub fn encode(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.is_empty() || bytes.len() % PIXEL_BYTES != 0 { return None; }
    let mut encoded = vec![0; bytes.len()];
    for (raw, block) in bytes.chunks(BLOCK_BYTES).zip(encoded.chunks_mut(BLOCK_BYTES)) {
        let count = raw.len() / PIXEL_BYTES;
        for lane in 0..4 {
            let mut previous = 0u16;
            let plane = lane * count * 2;
            for (index, pixel) in raw.chunks_exact(PIXEL_BYTES).enumerate() {
                let value = u16::from_le_bytes([pixel[lane * 2], pixel[lane * 2 + 1]]);
                let [low, high] = value.wrapping_sub(previous).to_le_bytes();
                block[plane + index] = low;
                block[plane + count + index] = high;
                previous = value;
            }
        }
    }
    Some(encoded)
}

/// Restore the original RGBA16F bytes, using at most one 64 KiB scratch block.
pub fn decode_in_place(bytes: &mut [u8]) -> bool {
    if bytes.is_empty() || bytes.len() % PIXEL_BYTES != 0 { return false; }
    let mut scratch = vec![0; bytes.len().min(BLOCK_BYTES)];
    for block in bytes.chunks_mut(BLOCK_BYTES) {
        scratch[..block.len()].copy_from_slice(block);
        let count = block.len() / PIXEL_BYTES;
        for lane in 0..4 {
            let mut previous = 0u16;
            let plane = lane * count * 2;
            for (index, pixel) in block.chunks_exact_mut(PIXEL_BYTES).enumerate() {
                let delta = u16::from_le_bytes([scratch[plane + index], scratch[plane + count + index]]);
                previous = previous.wrapping_add(delta);
                pixel[lane * 2..lane * 2 + 2].copy_from_slice(&previous.to_le_bytes());
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_byte_planes_preserve_wrapping_bit_patterns() {
        let bytes = [255, 255, 52, 18, 255, 127, 1, 0, 0, 0, 50, 18, 0, 128, 0, 0];
        let encoded = [255, 1, 255, 0, 52, 254, 18, 255, 255, 1, 127, 0, 1, 255, 0, 255];
        assert_eq!(encode(&bytes).unwrap(), encoded);
        let mut decoded = encoded;
        assert!(decode_in_place(&mut decoded));
        assert_eq!(decoded, bytes);
    }

    #[test]
    fn full_and_partial_blocks_roundtrip() {
        let bytes: Vec<u8> = (0..BLOCK_BYTES + 3 * PIXEL_BYTES).map(|index| (index * 239 + index / 11) as u8).collect();
        let mut encoded = encode(&bytes).unwrap();
        assert_eq!(&encoded[BLOCK_BYTES..], encode(&bytes[BLOCK_BYTES..]).unwrap());
        assert!(decode_in_place(&mut encoded));
        assert_eq!(encoded, bytes);
    }

    #[test]
    fn malformed_length_is_rejected() {
        assert!(encode(&[]).is_none());
        assert!(encode(&[0; PIXEL_BYTES - 1]).is_none());
        assert!(!decode_in_place(&mut []));
        assert!(!decode_in_place(&mut [0; BLOCK_BYTES + 1]));
    }
}
