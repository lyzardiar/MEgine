// Symphonia
// Copyright (c) 2019-2026 The Project Symphonia Developers.
// Compact codebook representation for the MEngine streaming residency budget.
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use symphonia::core::errors::{Result, decode_error};
use symphonia::core::io::ReadBitsRtl;
use super::common::ilog;

/// As defined in section 9.2.2 of the Vorbis I specification.
///
/// `float32_unpack` is intended to translate the packed binary representation of a Vorbis
/// codebook float value into the representation used by the decoder for floating point numbers.
#[inline(always)]
fn float32_unpack(x: u32) -> f32 {
    let mantissa = x & 0x1fffff;
    let sign = x & 0x80000000;
    let exponent = (x & 0x7fe00000) >> 21;
    let value = (mantissa as f32) * 2.0f32.powi(exponent as i32 - 788);
    if sign == 0 { value } else { -value }
}

fn synthesize_codewords(code_lens: &[u8]) -> Result<Vec<u32>> {
    // This codeword generation algorithm works by maintaining a table of the next valid codeword for
    // each codeword length.
    //
    // Consider a huffman tree. Each level of the tree correlates to a specific length of codeword.
    // For example, given a leaf node at level 2 of the huffman tree, that codeword would be 2 bits
    // long. Therefore, the table being maintained contains the codeword that would identify the next
    // available left-most node in the huffman tree at a given level. Therefore, this table can be
    // interrogated to get the next codeword in a simple lookup and the tree will fill-out in the
    // canonical order.
    //
    // Note however that, after selecting a codeword, C, of length N, all codewords of length > N
    // cannot use C as a prefix anymore. Therefore, all table entries for codeword lengths > N must
    // be updated such that these codewords are skipped over. Likewise, the table must be updated for
    // lengths < N to account for jumping between nodes.
    //
    // This algorithm is a modified version of the one found in the Vorbis reference implementation.
    let mut codewords = Vec::new();

    let mut next_codeword = [0u64; 33];

    for &len in code_lens.iter() {
        // This should always be true.
        debug_assert!(len <= 32);

        // Zero length codewords are invalid and ignored.
        if len == 0 {
            continue;
        }

        // The codeword length, N.
        let codeword_len = usize::from(len);

        // The selected codeword, C.
        let codeword = next_codeword[codeword_len];

        if (codeword >> len) > 0 {
            return decode_error("vorbis: codebook overspecified");
        }

        for i in (1..codeword_len + 1).rev() {
            // If the least significant bit (LSb) of the next codeword for codewords of length N
            // toggles from 1 to 0, that indicates the next-least-LSb will toggle. This means that
            // the next codeword will branch off a new parent node. Therefore, the next codeword for
            // codewords of length N will use the next codeword for codewords of length N-1 as its
            // prefix.
            if next_codeword[i] & 1 == 1 {
                if i == 1 {
                    next_codeword[1] += 1;
                }
                else {
                    next_codeword[i] = next_codeword[i - 1] << 1;
                }
                break;
            }

            // Otherwise, simply increment the next codeword for codewords of length N by 1. Iterate
            // again since there is now 1 branch dangling off the parent node. The parent must now be
            // incremented updated in the same way.
            next_codeword[i] += 1;
        }

        // Given a codeword, C, of length N bits, the codeword is a leaf on the tree and cannot have
        // any branches. Otherwise, another codeword would have C as its prefix and that is not
        // allowed. Therefore, if the next codeword for codewords of length N+1 uses codeword C as a
        // prefix, then the next codeword for codewords of length N+1 must be modified to branch off
        // the next codeword of length N instead. Then this modification must be propagated down the
        // tree in a similar pattern. In this way, all next codewords for codewords of lengths > N
        // that would've used C as a prefix are skipped over and can't be selected regardless of the
        // length of the next codeword.
        let branch = next_codeword[codeword_len];

        for (i, next) in next_codeword[codeword_len..].iter_mut().enumerate().skip(1) {
            // If the next codeword for this length of codewords is using the selected codeword, C,
            // as a prefix, move it to the next branch.
            if *next == codeword << i {
                *next = branch << i;
            }
            else {
                break;
            }
        }

        // Push the codeword.
        codewords.push(codeword as u32);
    }

    // Check that the tree is fully specified and complete. This means that the next codeword for
    // codes of length 1 to 32, inclusive, are saturated.
    let is_underspecified =
        next_codeword.iter().enumerate().skip(1).any(|(i, &c)| c & ((1u64 << i) - 1) != 0);

    if is_underspecified {
        return decode_error("vorbis: codebook underspecified");
    }

    Ok(codewords)
}


const LEAF: u32 = 1 << 31;

pub struct VorbisCodebook {
    branches: Box<[[u32; 2]]>,
    dimensions: u16,
    lookup: Option<Lookup>,
}

struct Lookup {
    values: Box<[u16]>,
    minimum: f32,
    delta: f32,
    sequence: bool,
    radix: bool,
}

impl VorbisCodebook {
    pub fn resident_bytes(&self) -> usize {
        size_of_val(&*self.branches) + self.lookup.as_ref().map_or(0, |lookup| size_of_val(&*lookup.values))
    }

    pub fn read<B: ReadBitsRtl>(bits: &mut B, available: &mut usize) -> Result<Self> {
        if bits.read_bits_leq32(24)? != 0x564342 { return decode_error("vorbis: invalid codebook sync"); }
        let dimensions = bits.read_bits_leq32(16)? as u16;
        let entries = bits.read_bits_leq32(24)?;
        if dimensions == 0 || entries == 0 { return decode_error("vorbis: empty codebook"); }

        let budget = *available / size_of::<[u32; 2]>();
        let mut lengths = Vec::new();
        let mut values = Vec::new();
        if bits.read_bool()? {
            if entries as usize > budget { return decode_error("vorbis: codebook budget exceeded"); }
            let mut length = bits.read_bits_leq32(5)? + 1;
            let mut entry = 0;
            while entry < entries {
                if length > 32 { return decode_error("vorbis: invalid codeword length"); }
                let count = bits.read_bits_leq32(ilog(entries - entry))?;
                if count > entries - entry { return decode_error("vorbis: invalid ordered codebook"); }
                lengths.extend(std::iter::repeat_n(length as u8, count as usize));
                entry += count;
                length += 1;
            }
            values.extend(0..entries);
        } else {
            let sparse = bits.read_bool()?;
            for entry in 0..entries {
                if sparse && !bits.read_bool()? { continue; }
                if lengths.len() >= budget { return decode_error("vorbis: codebook budget exceeded"); }
                lengths.push(bits.read_bits_leq32(5)? as u8 + 1);
                values.push(entry);
            }
        }
        if lengths == [1] {
            lengths.push(1);
            values.push(values[0]);
        }

        let codes = synthesize_codewords(&lengths)?;
        let mut branches = Vec::with_capacity(codes.len().saturating_sub(1));
        if !codes.is_empty() { branches.push([0u32; 2]); }
        for ((code, length), value) in codes.into_iter().zip(lengths).zip(values) {
            let mut node = 0;
            for bit in (1..length).rev() {
                let side = ((code >> bit) & 1) as usize;
                let mut child = branches[node][side];
                if child == 0 {
                    child = branches.len() as u32 + 1;
                    branches[node][side] = child;
                    branches.push([0; 2]);
                }
                if child & LEAF != 0 { return decode_error("vorbis: overlapping codewords"); }
                node = child as usize - 1;
            }
            let leaf = &mut branches[node][(code & 1) as usize];
            if *leaf != 0 { return decode_error("vorbis: overlapping codewords"); }
            *leaf = LEAF | value;
        }
        let branches = branches.into_boxed_slice();
        let bytes = size_of_val(&*branches);
        if bytes > *available { return decode_error("vorbis: codebook budget exceeded"); }
        *available -= bytes;

        let lookup = match bits.read_bits_leq32(4)? {
            0 => None,
            kind @ (1 | 2) => {
                let minimum = float32_unpack(bits.read_bits_leq32(32)?);
                let delta = float32_unpack(bits.read_bits_leq32(32)?);
                let value_bits = bits.read_bits_leq32(4)? + 1;
                let sequence = bits.read_bool()?;
                let count = if kind == 1 { lookup1_values(entries, dimensions) } else { entries.checked_mul(u32::from(dimensions)).unwrap_or(u32::MAX) };
                if count as usize > *available / size_of::<u16>() { return decode_error("vorbis: quantization table budget exceeded"); }
                if !minimum.is_finite() || !delta.is_finite() { return decode_error("vorbis: non-finite quantization parameters"); }
                let mut values = Vec::with_capacity(count as usize);
                for _ in 0..count { values.push(bits.read_bits_leq32(value_bits)? as u16); }
                let values = values.into_boxed_slice();
                *available -= size_of_val(&*values);
                Some(Lookup { values, minimum, delta, sequence, radix: kind == 1 })
            }
            _ => return decode_error("vorbis: unknown quantization lookup type"),
        };
        Ok(Self { branches, dimensions, lookup })
    }

    pub fn read_scalar<B: ReadBitsRtl>(&self, bits: &mut B) -> Result<u32> {
        let mut node = 0;
        for _ in 0..32 {
            let Some(branch) = self.branches.get(node) else { break; };
            let next = branch[usize::from(bits.read_bool()?)];
            if next & LEAF != 0 { return Ok(next & !LEAF); }
            if next == 0 { break; }
            node = next as usize - 1;
        }
        decode_error("vorbis: invalid codeword")
    }

    pub fn read_vq<B: ReadBitsRtl>(&self, bits: &mut B) -> Result<impl ExactSizeIterator<Item = f32> + '_> {
        let mut index = self.read_scalar(bits)? as usize;
        let Some(lookup) = &self.lookup else { return decode_error("vorbis: not a quantized codebook"); };
        let dimensions = self.dimensions as usize;
        if !lookup.radix { index *= dimensions; }
        let mut last = 0.0;
        Ok((0..dimensions).map(move |_| {
            let offset = if lookup.radix {
                let offset = index % lookup.values.len();
                index /= lookup.values.len();
                offset
            } else {
                let offset = index;
                index += 1;
                offset
            };
            let value = f32::from(lookup.values[offset]) * lookup.delta + lookup.minimum + last;
            if lookup.sequence { last = value; }
            value
        }))
    }

    pub fn dimensions(&self) -> u16 { self.dimensions }
}

fn lookup1_values(entries: u32, dimensions: u16) -> u32 {
    let fits = |base: u32| base.checked_pow(u32::from(dimensions)).is_some_and(|power| power <= entries);
    let mut low = 1;
    let mut high = entries;
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if fits(mid) { low = mid; } else { high = mid - 1; }
    }
    low
}
