//! Some encoders omit only the last data chunk's alignment byte and
//! record the exact unpadded file length in the RIFF header. Normalize
//! that copy before the shared cooker validates the complete WAV.
pub(super) fn pad_final_data(bytes: &mut Vec<u8>) {
    let end = bytes.len();
    if end < 20 || end % 2 == 0 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return;
    }
    let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if size as u64 + 8 != end as u64 || size == u32::MAX {
        return;
    }
    let mut offset = 12;
    while end - offset >= 8 {
        let header = &bytes[offset..offset + 8];
        let len = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        offset += 8;
        if len > end - offset {
            return;
        }
        if &header[..4] == b"data" {
            if len % 2 == 1 && len == end - offset {
                bytes[4..8].copy_from_slice(&(size + 1).to_le_bytes());
                bytes.push(0);
            }
            return;
        }
        offset += len;
        if offset == end {
            return;
        }
        offset += len % 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut buf = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        buf.extend(11025_u32.to_le_bytes());
        buf.extend(11025_u32.to_le_bytes());
        buf.extend(b"\x01\0\x08\0JUNK\x01\0\0\0Z\0data\x03\0\0\0\x00\x80\xff");
        let size = buf.len() as u32 - 8;
        buf[4..8].copy_from_slice(&size.to_le_bytes());
        buf
    }

    #[test]
    fn aligns_only_the_final_byte_of_a_complete_odd_sized_pcm_chunk() {
        let original = sample();
        let mut normalized = original.clone();
        pad_final_data(&mut normalized);
        assert_eq!(normalized.len(), original.len() + 1);
        assert_eq!(normalized.last(), Some(&0));
        assert_eq!(&normalized[8..original.len()], &original[8..]);
        let size = u32::from_le_bytes(normalized[4..8].try_into().unwrap());
        assert_eq!(size as usize + 8, normalized.len());
        let padded = normalized.clone();
        pad_final_data(&mut normalized);
        assert_eq!(normalized, padded);
    }

    #[test]
    fn does_not_repair_truncated_samples_bad_sizes_or_unrelated_chunks() {
        let original = sample();
        for (offset, byte) in [(0, b'X'), (4, 1), (8, b'X'), (40, 255), (46, b'X'), (50, 5)] {
            let mut input = original.clone();
            input[offset] = byte;
            let expected = input.clone();
            pad_final_data(&mut input);
            assert_eq!(input, expected);
        }
        for n in 0..original.len() {
            let mut truncated = original[..n].to_vec();
            pad_final_data(&mut truncated);
            assert_eq!(truncated, original[..n]);
        }
    }
}
