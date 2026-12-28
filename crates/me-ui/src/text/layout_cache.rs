//! Keep one least-recently-used order per layout domain.

use super::{CachedLayout, FontKind, LayoutKey, MAX_LAYOUT_CACHE_ENTRIES, ShapedTextMetrics};
use super::raster::CachedGlyph;
use std::{borrow::{Borrow, Cow}, collections::HashMap, hash::{BuildHasherDefault, Hasher}, sync::Arc};

const MAX_MEASURE_CACHE_ENTRIES: usize = 2048;
const MAX_ELLIPSIS_CACHE_ENTRIES: usize = 256;
const MAX_FULL_ELLIPSIS_CACHE_ENTRIES: usize = 64;

#[derive(Clone, Copy)]
pub(super) enum EllipsisLayout {
    Full,
    Candidate,
}

/// Fast non-cryptographic hasher for internal bounded text caches (no extra crate dep).
#[derive(Default)]
struct FxHasher(u64);

impl FxHasher {
    const K: u64 = 0x517cc1b727220a95;
    #[inline]
    fn add_word(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(Self::K);
    }
}

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 { self.0 }
    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            self.add_word(u64::from_ne_bytes(bytes[..8].try_into().unwrap()));
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            self.add_word(u32::from_ne_bytes(bytes[..4].try_into().unwrap()) as u64);
            bytes = &bytes[4..];
        }
        if bytes.len() >= 2 {
            self.add_word(u16::from_ne_bytes(bytes[..2].try_into().unwrap()) as u64);
            bytes = &bytes[2..];
        }
        if let Some(&b) = bytes.first() {
            self.add_word(b as u64);
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) { self.add_word(i as u64); }
    #[inline]
    fn write_u32(&mut self, i: u32) { self.add_word(i as u64); }
    #[inline]
    fn write_u64(&mut self, i: u64) { self.add_word(i); }
    #[inline]
    fn write_usize(&mut self, i: usize) { self.add_word(i as u64); }
}

type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;

/// Lookup borrows the caller's text, including the icon's stack buffer. Only
/// a new entry owns the string. Hash/Eq are identical for either Cow variant.
#[derive(Clone, PartialEq, Eq, Hash)]
struct StoredKey(Arc<LayoutKey<'static>>);

impl<'a> Borrow<LayoutKey<'a>> for StoredKey {
    fn borrow(&self) -> &LayoutKey<'a> { &self.0 }
}

impl StoredKey {
    fn new(key: LayoutKey<'_>) -> Self {
        let LayoutKey { text, font_size_q, max_width_q, max_height_q, font, mode, canvas_stack, rich, inline } = key;
        Self(Arc::new(LayoutKey { text: Cow::Owned(text.into_owned()), font_size_q, max_width_q, max_height_q, font, mode, canvas_stack, rich, inline }))
    }
}

#[derive(Default)]
struct WidgetGlyphs {
    generation: u64,
    regions: Vec<Option<CachedGlyph>>,
}

#[derive(Default)]
pub(super) struct LayoutCache {
    editor: Domain,
    canvas: Domain,
    ellipsis_full: Domain,
    ellipsis_candidates: Domain,
}

impl LayoutCache {
    fn domain(&mut self, key: &LayoutKey<'_>) -> &mut Domain {
        if key.canvas_stack.is_some() { &mut self.canvas } else { &mut self.editor }
    }

    pub(super) fn get(&mut self, key: &LayoutKey<'_>) -> Option<Arc<CachedLayout>> {
        self.domain(key).get(key)
    }

    pub(super) fn insert(&mut self, key: LayoutKey<'_>, value: Arc<CachedLayout>) {
        self.domain(&key).insert(key, value, MAX_LAYOUT_CACHE_ENTRIES);
    }

    fn ellipsis_domain(&mut self, kind: EllipsisLayout) -> (&mut Domain, usize) {
        match kind {
            EllipsisLayout::Full => (&mut self.ellipsis_full, MAX_FULL_ELLIPSIS_CACHE_ENTRIES),
            EllipsisLayout::Candidate => (&mut self.ellipsis_candidates, MAX_ELLIPSIS_CACHE_ENTRIES),
        }
    }

    pub(super) fn get_ellipsis(&mut self, key: &LayoutKey<'_>, kind: EllipsisLayout) -> Option<Arc<CachedLayout>> {
        self.ellipsis_domain(kind).0.get(key)
    }

    pub(super) fn insert_ellipsis(&mut self, key: LayoutKey<'_>, value: Arc<CachedLayout>, kind: EllipsisLayout) {
        let (domain, capacity) = self.ellipsis_domain(kind);
        domain.insert(key, value, capacity);
    }

    /// The just-shaped widget was touched or inserted at the head of its LRU.
    /// Keep GPU regions local to that entry, never to shared Canvas layouts.
    pub(super) fn widget_regions(&mut self, layout: &Arc<CachedLayout>, generation: u64, count: usize) -> Option<&mut [Option<CachedGlyph>]> {
        let entry = self.editor.entries.get_mut(self.editor.newest?)?;
        if !Arc::ptr_eq(layout, &entry.value) { return None; }
        let glyphs = &mut entry.widget;
        if glyphs.generation != generation || glyphs.regions.len() != count {
            glyphs.generation = generation;
            glyphs.regions.clear();
            glyphs.regions.resize(count, None);
        }
        Some(&mut glyphs.regions)
    }

    #[cfg(any(test, feature = "font"))]
    pub(super) fn clear_canvas(&mut self) { self.canvas.clear(); }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize { self.editor.entries.len() + self.canvas.entries.len() }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool { self.len() == 0 }

    #[cfg(test)]
    pub(super) fn values(&self) -> impl Iterator<Item = &Arc<CachedLayout>> {
        self.editor.entries.iter().chain(&self.canvas.entries).map(|entry| &entry.value)
    }

    #[cfg(test)]
    pub(super) fn clear(&mut self) {
        self.editor.clear();
        self.ellipsis_full.clear();
        self.ellipsis_candidates.clear();
        self.clear_canvas();
    }
}

#[derive(Clone, Copy, Default)]
struct Links {
    older: Option<usize>,
    newer: Option<usize>,
}

struct Entry {
    key: StoredKey,
    widget: WidgetGlyphs,
    value: Arc<CachedLayout>,
    links: Links,
}

/// Stable indices avoid moving entries or allocating queue nodes on hits.
/// The hash map and entry array share the key without copying its text or rich spans.
#[derive(Default)]
struct Domain {
    index: FxHashMap<StoredKey, usize>,
    entries: Vec<Entry>,
    oldest: Option<usize>,
    newest: Option<usize>,
}

impl Domain {
    fn get(&mut self, key: &LayoutKey<'_>) -> Option<Arc<CachedLayout>> {
        let &index = self.index.get(key)?;
        self.touch(index);
        Some(Arc::clone(&self.entries[index].value))
    }

    fn insert(&mut self, key: LayoutKey<'_>, value: Arc<CachedLayout>, capacity: usize) {
        if let Some(&index) = self.index.get(&key) {
            self.entries[index].value = value;
            self.entries[index].widget = WidgetGlyphs::default();
            self.touch(index);
            return;
        }
        let key = StoredKey::new(key);
        let new = Entry { key: key.clone(), value, widget: WidgetGlyphs::default(), links: Links::default() };
        let index = if self.entries.len() == capacity {
            let index = self.oldest.expect("full layout cache has an oldest entry");
            self.detach(index);
            self.index.remove(&self.entries[index].key);
            self.entries[index] = new;
            index
        } else {
            let index = self.entries.len();
            self.entries.push(new);
            index
        };
        self.index.insert(key, index);
        self.push_newest(index);
    }

    fn touch(&mut self, index: usize) {
        if self.newest == Some(index) { return; }
        self.detach(index);
        self.push_newest(index);
    }

    fn detach(&mut self, index: usize) {
        let Links { older, newer } = self.entries[index].links;
        if let Some(older) = older { self.entries[older].links.newer = newer; }
        else { self.oldest = newer; }
        if let Some(newer) = newer { self.entries[newer].links.older = older; }
        else { self.newest = older; }
    }

    fn push_newest(&mut self, index: usize) {
        let older = self.newest.replace(index);
        self.entries[index].links = Links { older, newer: None };
        if let Some(older) = older { self.entries[older].links.newer = Some(index); }
        else { self.oldest = Some(index); }
    }

    #[cfg(any(test, feature = "font"))]
    fn clear(&mut self) {
        self.index.clear();
        self.entries.clear();
        self.oldest = None;
        self.newest = None;
    }
}

#[derive(Clone, Eq, PartialEq, Hash)]
pub(super) struct MeasureKey<'a> {
    pub(super) text: Cow<'a, str>,
    pub(super) font_size_bits: u32,
    pub(super) max_width_bits: u32,
    pub(super) font: FontKind,
}

#[derive(Clone, Eq, PartialEq, Hash)]
struct StoredMeasureKey(Arc<MeasureKey<'static>>);

impl<'a> Borrow<MeasureKey<'a>> for StoredMeasureKey {
    fn borrow(&self) -> &MeasureKey<'a> { &self.0 }
}

struct MeasureEntry {
    key: StoredMeasureKey,
    value: ShapedTextMetrics,
    links: Links,
}

/// Bounded LRU cache for `TextEngine::measure_with` with zero-allocation borrowed lookups.
#[derive(Default)]
pub(super) struct MeasureCache {
    index: FxHashMap<StoredMeasureKey, usize>,
    entries: Vec<MeasureEntry>,
    oldest: Option<usize>,
    newest: Option<usize>,
}

impl MeasureCache {
    pub(super) fn get(&mut self, key: &MeasureKey<'_>) -> Option<ShapedTextMetrics> {
        let &index = self.index.get(key)?;
        self.touch(index);
        Some(self.entries[index].value)
    }

    pub(super) fn insert(&mut self, key: MeasureKey<'_>, value: ShapedTextMetrics) {
        if let Some(&index) = self.index.get(&key) {
            self.entries[index].value = value;
            self.touch(index);
            return;
        }
        let owned = StoredMeasureKey(Arc::new(MeasureKey {
            text: Cow::Owned(key.text.into_owned()),
            font_size_bits: key.font_size_bits,
            max_width_bits: key.max_width_bits,
            font: key.font,
        }));
        let entry = MeasureEntry { key: owned.clone(), value, links: Links::default() };
        let index = if self.entries.len() == MAX_MEASURE_CACHE_ENTRIES {
            let index = self.oldest.expect("full measure cache has an oldest entry");
            self.detach(index);
            self.index.remove(&self.entries[index].key);
            self.entries[index] = entry;
            index
        } else {
            let index = self.entries.len();
            self.entries.push(entry);
            index
        };
        self.index.insert(owned, index);
        self.push_newest(index);
    }

    fn touch(&mut self, index: usize) {
        if self.newest == Some(index) { return; }
        self.detach(index);
        self.push_newest(index);
    }

    fn detach(&mut self, index: usize) {
        let Links { older, newer } = self.entries[index].links;
        if let Some(older) = older { self.entries[older].links.newer = newer; }
        else { self.oldest = newer; }
        if let Some(newer) = newer { self.entries[newer].links.older = older; }
        else { self.newest = older; }
    }

    fn push_newest(&mut self, index: usize) {
        let older = self.newest.replace(index);
        self.entries[index].links = Links { older, newer: None };
        if let Some(older) = older { self.entries[older].links.newer = Some(index); }
        else { self.oldest = Some(index); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{FontKind, LayoutMode, ShapedTextMetrics};

    fn key<'a>(text: impl Into<String>, canvas: bool) -> LayoutKey<'a> {
        LayoutKey { text: Cow::Owned(text.into()), font_size_q: 120, max_width_q: 190, max_height_q: 20, font: FontKind::Sans,
            mode: if canvas { LayoutMode::Canvas { line_height_bits: 16.0_f32.to_bits(), wrap: true, edit: false } } else { LayoutMode::Widget },
            canvas_stack: canvas.then_some((1, 0)), rich: None, inline: Vec::new() }
    }

    fn layout() -> Arc<CachedLayout> {
        Arc::new(CachedLayout { metrics: ShapedTextMetrics::default(), preferred_width: None, runs: Vec::new(),
            missing: Vec::new(), registered_fonts: false })
    }

    #[test]
    fn ui_paint_borrowed_key_is_owned_on_insert_and_reuses_the_entry_on_hit() {
        let mut cache = LayoutCache::default();
        let value = layout();
        let mut text = String::from("Project 搜索");
        let borrowed = LayoutKey { text: Cow::Borrowed(text.as_str()), ..key("", false) };
        cache.insert(borrowed, value.clone());
        text.clear();
        let query = key("Project 搜索", false);
        assert!(Arc::ptr_eq(&cache.get(&query).unwrap(), &value));
        let text = String::from("Project 搜索");
        let mut probe = LayoutKey { text: Cow::Borrowed(text.as_str()), ..key("", false) };
        assert!(Arc::ptr_eq(&cache.get(&probe).unwrap(), &value));
        probe.max_width_q += 1;
        assert!(cache.get(&probe).is_none());
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn text_layout_cache_scrolling_preserves_hot_title_and_recent_pages() {
        let mut cache = LayoutCache::default();
        let title = layout();
        cache.insert(key("Project", false), Arc::clone(&title));
        let rows = layout();
        let page_size = 24;
        let pages = MAX_LAYOUT_CACHE_ENTRIES.div_ceil(page_size) * 3;
        for page in 0..pages {
            // The title and two overlapping rows stay on screen while novel pages pass through.
            assert!(Arc::ptr_eq(&cache.get(&key("Project", false)).unwrap(), &title));
            if page > 0 {
                for row in (page * page_size - 2)..(page * page_size) {
                    assert!(cache.get(&key(format!("File {row}"), false)).is_some());
                }
            }
            for row in (page * page_size)..((page + 1) * page_size) {
                cache.insert(key(format!("File {row}"), false), Arc::clone(&rows));
            }
            assert!(cache.len() <= MAX_LAYOUT_CACHE_ENTRIES);
        }
        assert_eq!(cache.len(), MAX_LAYOUT_CACHE_ENTRIES);
        assert!(cache.get(&key("File 0", false)).is_none());
        for row in ((pages - 2) * page_size)..(pages * page_size) {
            assert!(cache.get(&key(format!("File {row}"), false)).is_some());
        }
        // Revisiting the oldest page can replace just one cold entry per new row.
        cache.insert(key("File 0", false), Arc::clone(&rows));
        assert!(cache.get(&key("File 0", false)).is_some());
        assert_eq!(cache.len(), MAX_LAYOUT_CACHE_ENTRIES);
        assert!(Arc::ptr_eq(&cache.get(&key("Project", false)).unwrap(), &title));
    }

    #[test]
    fn ui_paint_ellipsis_domains_evict_independently_of_completed_layouts() {
        let mut cache = LayoutCache::default();
        let layout = layout();
        let editor = key("Retained editor row", false);
        cache.insert(editor.clone(), layout.clone());
        let candidate = |i| LayoutKey { mode: LayoutMode::Ellipsis, ..key(format!("Scope {i}…"), false) };
        for i in 0..MAX_ELLIPSIS_CACHE_ENTRIES {
            cache.insert_ellipsis(candidate(i), layout.clone(), EllipsisLayout::Candidate);
        }
        assert!(cache.get_ellipsis(&candidate(0), EllipsisLayout::Candidate).is_some());
        cache.insert_ellipsis(candidate(MAX_ELLIPSIS_CACHE_ENTRIES), layout.clone(), EllipsisLayout::Candidate);
        assert!(cache.get_ellipsis(&candidate(0), EllipsisLayout::Candidate).is_some());
        assert!(cache.get_ellipsis(&candidate(1), EllipsisLayout::Candidate).is_none());
        assert!(cache.get_ellipsis(&candidate(0), EllipsisLayout::Full).is_none());
        for i in 0..=MAX_FULL_ELLIPSIS_CACHE_ENTRIES {
            cache.insert_ellipsis(candidate(i), layout.clone(), EllipsisLayout::Full);
        }
        assert!(cache.get_ellipsis(&candidate(0), EllipsisLayout::Full).is_none());
        assert!(cache.get_ellipsis(&candidate(0), EllipsisLayout::Candidate).is_some());
        assert_eq!(cache.ellipsis_full.entries.len(), MAX_FULL_ELLIPSIS_CACHE_ENTRIES);
        assert_eq!(cache.ellipsis_candidates.entries.len(), MAX_ELLIPSIS_CACHE_ENTRIES);
        assert!(cache.get(&editor).is_some());
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn text_layout_cache_domain_capacity_and_canvas_font_invalidation_are_independent() {
        let mut cache = LayoutCache::default();
        let editor = layout();
        let canvas = layout();
        cache.insert(key("Same text", false), Arc::clone(&editor));
        cache.insert(key("Same text", true), Arc::clone(&canvas));
        for row in 0..MAX_LAYOUT_CACHE_ENTRIES - 1 {
            cache.insert(key(format!("Editor {row}"), false), Arc::clone(&editor));
            cache.insert(key(format!("Canvas {row}"), true), Arc::clone(&canvas));
        }
        assert_eq!(cache.len(), MAX_LAYOUT_CACHE_ENTRIES * 2);
        cache.insert(key("Next Canvas page", true), Arc::clone(&canvas));
        assert_eq!(cache.len(), MAX_LAYOUT_CACHE_ENTRIES * 2);
        assert!(cache.get(&key("Same text", true)).is_none());
        assert!(Arc::ptr_eq(&cache.get(&key("Same text", false)).unwrap(), &editor));
        cache.clear_canvas();
        assert_eq!(cache.len(), MAX_LAYOUT_CACHE_ENTRIES);
        cache.insert(key("Same text", true), Arc::clone(&canvas));
        assert!(Arc::ptr_eq(&cache.get(&key("Same text", true)).unwrap(), &canvas));
        assert_eq!(cache.len(), MAX_LAYOUT_CACHE_ENTRIES + 1);
    }

    #[test]
    fn text_layout_cache_keys_keep_canvas_font_epochs_and_inline_sizes_distinct() {
        let mut cache = LayoutCache::default();
        let previous = layout();
        let current = layout();
        let mut inline = key("标题\u{fffc}", true);
        inline.inline.push((2, 1.0_f32.to_bits(), 1.0_f32.to_bits()));
        cache.insert(inline.clone(), Arc::clone(&previous));
        let mut wider = inline.clone();
        wider.inline[0].1 = 2.0_f32.to_bits();
        assert!(cache.get(&wider).is_none());
        cache.insert(wider.clone(), Arc::clone(&current));
        assert!(Arc::ptr_eq(&cache.get(&inline).unwrap(), &previous));
        assert!(Arc::ptr_eq(&cache.get(&wider).unwrap(), &current));
        wider.canvas_stack = Some((1, 1));
        assert!(cache.get(&wider).is_none());
    }
}
