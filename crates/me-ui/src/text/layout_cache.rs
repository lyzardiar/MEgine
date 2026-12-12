//! Keep one least-recently-used order per layout domain.

use super::{CachedLayout, LayoutKey, MAX_LAYOUT_CACHE_ENTRIES};
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub(super) struct LayoutCache {
    editor: Domain,
    canvas: Domain,
}

impl LayoutCache {
    fn domain(&mut self, key: &LayoutKey) -> &mut Domain {
        if key.canvas_stack.is_some() { &mut self.canvas } else { &mut self.editor }
    }

    pub(super) fn get(&mut self, key: &LayoutKey) -> Option<Arc<CachedLayout>> {
        self.domain(key).get(key)
    }

    pub(super) fn insert(&mut self, key: LayoutKey, value: Arc<CachedLayout>) {
        self.domain(&key).insert(key, value);
    }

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
        self.clear_canvas();
    }
}

#[derive(Clone, Copy, Default)]
struct Links {
    older: Option<usize>,
    newer: Option<usize>,
}

struct Entry {
    key: Arc<LayoutKey>,
    value: Arc<CachedLayout>,
    links: Links,
}

/// Stable indices avoid moving entries or allocating queue nodes on hits.
/// The hash map and entry array share the key without copying its text or rich spans.
#[derive(Default)]
struct Domain {
    index: HashMap<Arc<LayoutKey>, usize>,
    entries: Vec<Entry>,
    oldest: Option<usize>,
    newest: Option<usize>,
}

impl Domain {
    fn get(&mut self, key: &LayoutKey) -> Option<Arc<CachedLayout>> {
        let &index = self.index.get(key)?;
        self.touch(index);
        Some(Arc::clone(&self.entries[index].value))
    }

    fn insert(&mut self, key: LayoutKey, value: Arc<CachedLayout>) {
        if let Some(&index) = self.index.get(&key) {
            self.entries[index].value = value;
            self.touch(index);
            return;
        }
        let key = Arc::new(key);
        let new = Entry { key: Arc::clone(&key), value, links: Links::default() };
        let index = if self.entries.len() == MAX_LAYOUT_CACHE_ENTRIES {
            let index = self.oldest.expect("full layout cache has an oldest entry");
            self.detach(index);
            self.index.remove(self.entries[index].key.as_ref());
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

    fn clear(&mut self) {
        self.index.clear();
        self.entries.clear();
        self.oldest = None;
        self.newest = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{FontKind, LayoutMode, ShapedTextMetrics};

    fn key(text: impl Into<String>, canvas: bool) -> LayoutKey {
        LayoutKey { text: text.into(), font_size_q: 120, max_width_q: 190, max_height_q: 20, font: FontKind::Sans,
            mode: if canvas { LayoutMode::Canvas { line_height_bits: 16.0_f32.to_bits(), wrap: true, edit: false } } else { LayoutMode::Widget },
            canvas_stack: canvas.then_some((1, 0)), rich: None, inline: Vec::new() }
    }

    fn layout() -> Arc<CachedLayout> {
        Arc::new(CachedLayout { metrics: ShapedTextMetrics::default(), preferred_width: None, runs: Vec::new(),
            missing: Vec::new(), registered_fonts: false })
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
