use super::corrupt;
use crate::AssetError;
use symphonia::core::io::{BitReaderRtl, ReadBitsRtl};

/// Check encoded dimensions before the decoder allocates table storage.
/// Limit aggregate entries and expanded vector values independently of input length.
pub(super) fn check_codebooks(setup: &[u8]) -> Result<(), AssetError> {
    scan(setup).map_err(|err| corrupt(format!("Vorbis codebook: {err}")))
}

fn scan(setup: &[u8]) -> std::io::Result<()> {
    let mut bits = BitReaderRtl::new(setup);
    let mut entry_budget = 1 << 18;
    let mut lookup_budget = 1 << 20;
    let books = bits.read_bits_leq32(8)? + 1;
    for _ in 0..books {
        if bits.read_bits_leq32(24)? != 0x564342 { return Err(invalid("invalid sync word")); }
        let dimensions = bits.read_bits_leq32(16)?;
        let entries = bits.read_bits_leq32(24)?;
        if dimensions == 0 || entries == 0 || entries > entry_budget { return Err(invalid("table dimensions exceed import budget")); }
        entry_budget -= entries;

        if bits.read_bool()? {
            let mut width = bits.read_bits_leq32(5)? + 1;
            let mut entries_left = entries;
            while entries_left > 0 {
                if width > 32 { return Err(invalid("invalid ordered codeword lengths")); }
                let count = bits.read_bits_leq32(u32::BITS - entries_left.leading_zeros())?;
                if count > entries_left { return Err(invalid("invalid ordered codeword count")); }
                entries_left -= count;
                width += 1;
            }
        } else if bits.read_bool()? {
            for _ in 0..entries {
                if bits.read_bool()? { bits.ignore_bits(5)?; }
            }
        } else {
            bits.ignore_bits(entries * 5)?;
        }

        let lookup = bits.read_bits_leq32(4)?;
        if lookup == 0 { continue; }
        if lookup > 2 { return Err(invalid("unknown vector lookup type")); }
        let expanded = entries.checked_mul(dimensions).filter(|&size| size <= lookup_budget).ok_or_else(|| invalid("vector lookup exceeds import budget"))?;
        lookup_budget -= expanded;
        bits.ignore_bits(64)?;
        let width = bits.read_bits_leq32(4)? + 1;
        bits.ignore_bits(1)?;
        let encoded = if lookup == 1 { lookup1_entries(entries, dimensions) } else { expanded };
        bits.ignore_bits(encoded * width)?;
    }
    Ok(())
}

fn lookup1_entries(entries: u32, dimensions: u32) -> u32 {
    let (mut low, mut high) = (1, entries + 1);
    while low + 1 < high {
        let mid = low + (high - low) / 2;
        if mid.checked_pow(dimensions).is_some_and(|count| count <= entries) { low = mid; }
        else { high = mid; }
    }
    low
}

fn invalid(message: &'static str) -> std::io::Error { std::io::Error::new(std::io::ErrorKind::InvalidData, message) }
