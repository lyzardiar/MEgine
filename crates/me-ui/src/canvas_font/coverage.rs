use cosmic_text::skrifa::raw::{FontData, FontRead, tables::cmap::{Cmap, CmapSubtable, PlatformId}};
use std::collections::HashMap;
use ttf_parser::{Face, Tag};

#[derive(Default)]
struct VariationCoverage {
    defaults: Vec<(u32, u32)>,
    overrides: HashMap<u32, bool>,
}

pub(super) struct FontCodepointMap {
    ascii_mask: [u64; 2],
    non_ascii_ranges: Box<[(u32, u32)]>,
    variation_pairs: HashMap<u32, VariationCoverage>,
}

impl FontCodepointMap {
    pub fn new(face: &Face<'_>) -> Self {
        let mut candidates = Vec::new();
        if let Some(cmap) = face.tables().cmap {
            for subtable in cmap.subtables.into_iter().filter(|subtable| subtable.is_unicode()) {
                use ttf_parser::cmap::Format::{ManyToOneRangeMappings, SegmentedCoverage};
                if !matches!(subtable.format, SegmentedCoverage(_) | ManyToOneRangeMappings(_)) {
                    subtable.codepoints(|code| candidates.push((code, code)));
                }
            }
        }
        let raw_cmap = face.raw_face().table(Tag::from_bytes(b"cmap")).and_then(|bytes| Cmap::read(FontData::new(bytes)).ok());
        if let Some(cmap) = &raw_cmap {
            for encoding in cmap.encoding_records() {
                let unicode = encoding.platform_id() == PlatformId::Unicode
                    || (encoding.platform_id() == PlatformId::Windows && matches!(encoding.encoding_id(), 1 | 10));
                if !unicode { continue; }
                match encoding.subtable(cmap.offset_data()) {
                    Ok(CmapSubtable::Format12(table)) => candidates.extend(table.groups().iter().map(|g| (g.start_char_code(), g.end_char_code()))),
                    Ok(CmapSubtable::Format13(table)) => candidates.extend(table.groups().iter().map(|g| (g.start_char_code(), g.end_char_code()))),
                    _ => {}
                }
            }
        }
        // SFNT ranges are u32. Merge and cap to Unicode before enumerating
        // candidates so an out-of-range or overlapping cmap stays bounded.
        candidates.sort_unstable();
        let mut merged = Vec::new();
        for (start, end) in candidates {
            let end = end.min(char::MAX as u32);
            if start <= end { append_range(&mut merged, start, end); }
        }
        let mut ascii_mask = [0; 2];
        let mut ranges = Vec::new();
        for code in merged.into_iter().flat_map(|(start, end)| start..=end) {
            if char::from_u32(code).and_then(|ch| face.glyph_index(ch)).is_some_and(|gid| gid.0 != 0 && gid.0 < face.number_of_glyphs()) {
                if code < 128 { ascii_mask[code as usize / 64] |= 1 << (code % 64); }
                else { append_range(&mut ranges, code, code); }
            }
        }
        let variation_pairs = raw_cmap.map_or_else(HashMap::new, |cmap| variation_pairs(cmap, face.number_of_glyphs()));
        Self { ascii_mask, non_ascii_ranges: ranges.into_boxed_slice(), variation_pairs }
    }

    pub fn contains(&self, ch: char) -> bool {
        let code = ch as u32;
        if code < 128 { return self.ascii_mask[code as usize / 64] & (1 << (code % 64)) != 0; }
        let pos = self.non_ascii_ranges.partition_point(|&(_, end)| end < code);
        self.non_ascii_ranges.get(pos).is_some_and(|&(start, _)| start <= code)
    }

    pub fn contains_variation(&self, base: char, selector: char) -> bool {
        let Some(variants) = self.variation_pairs.get(&(selector as u32)) else { return false; };
        let code = base as u32;
        variants.overrides.get(&code).copied().unwrap_or_else(|| {
            self.contains(base) && variants.defaults.iter().any(|&(start, end)| (start..=end).contains(&code))
        })
    }
}

fn append_range(ranges: &mut Vec<(u32, u32)>, start: u32, end: u32) {
    if let Some((_, last)) = ranges.last_mut().filter(|range| start <= range.1 + 1) {
        *last = (*last).max(end);
    } else {
        ranges.push((start, end));
    }
}

fn variation_pairs(cmap: Cmap<'_>, glyph_count: u16) -> HashMap<u32, VariationCoverage> {
    let mut selectors: HashMap<u32, VariationCoverage> = HashMap::new();
    for encoding in cmap.encoding_records() {
        let Ok(CmapSubtable::Format14(table)) = encoding.subtable(cmap.offset_data()) else { continue; };
        for selector in table.var_selector() {
            let variants = selectors.entry(u32::from(selector.var_selector())).or_default();
            if let Some(Ok(defaults)) = selector.default_uvs(table.offset_data()) {
                variants.defaults.extend(defaults.ranges().iter().map(|range| {
                    let start = u32::from(range.start_unicode_value());
                    (start, start + u32::from(range.additional_count()))
                }));
            }
            if let Some(Ok(mappings)) = selector.non_default_uvs(table.offset_data()) {
                variants.overrides.extend(mappings.uvs_mapping().iter().map(|mapping| {
                    (u32::from(mapping.unicode_value()), (1..glyph_count).contains(&mapping.glyph_id()))
                }));
            }
        }
    }
    selectors
}
