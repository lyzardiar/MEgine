//! Display names for materialized Project grid tiles. Asset commands keep the original name.
use crate::kit;
use me_ui::FontKind;
use std::{cell::RefCell, collections::HashMap, path::Path};
use unicode_segmentation::UnicodeSegmentation;

pub(super) const FONT_SIZE: f32 = 12.0;
const CAPACITY: usize = 2048;

#[derive(Default)]
struct Captions {
    width: u32,
    labels: HashMap<String, String>,
}

thread_local! {
    static CAPTIONS: RefCell<Captions> = RefCell::new(Captions::default());
}

pub(super) fn display(name: &str, width: f32) -> String {
    CAPTIONS.with(|cache| cache.borrow_mut().label(name, width.floor() as u32, |s| kit::measure(s, FONT_SIZE, FontKind::Sans)))
}

impl Captions {
    fn label(&mut self, name: &str, width: u32, measure: impl FnMut(&str) -> f32) -> String {
        if self.width != width {
            self.labels.clear();
            self.width = width;
        }
        if let Some(label) = self.labels.get(name) { return label.clone(); }
        if self.labels.len() >= CAPACITY { self.labels.clear(); }
        let label = fit(name, width as f32, measure);
        self.labels.insert(name.to_owned(), label.clone());
        label
    }
}

fn fit(name: &str, width: f32, mut measure: impl FnMut(&str) -> f32) -> String {
    if measure(name) <= width { return name.to_owned(); }
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    // A thumbnail identifies ordinary raster images. For compound author files
    // retain the meaningful type (e.g. ".prefab") before the serialization suffix.
    let image = ["png", "jpg", "jpeg", "webp"].iter().any(|e| ext.eq_ignore_ascii_case(e));
    let wrapper = ["ron", "json"].iter().any(|e| ext.eq_ignore_ascii_case(e)) && Path::new(stem).extension().is_some();
    let base = if image || wrapper { stem } else { name };
    if base != name && measure(base) <= width { return base.to_owned(); }

    let offsets: Vec<_> = base.grapheme_indices(true).map(|(i, _)| i).chain(std::iter::once(base.len())).collect();
    let count = offsets.len() - 1;
    // Reserve trailing digits as a group when possible. Otherwise balance both
    // ends of the name. Each probe shapes the exact result, including the ellipsis.
    let digits = base.chars().rev().take_while(|c| c.is_numeric()).count();
    let typed_tail = if wrapper { Path::new(stem).extension().and_then(|e| e.to_str()).map_or(0, |e| e.graphemes(true).count() + 1) } else { 0 };
    let preferred_tail = digits.max(typed_tail);
    let mut best = "…".to_owned();
    let mut lo = 0;
    let mut hi = count.saturating_sub(1);
    while lo < hi {
        let kept = (lo + hi).div_ceil(2);
        let tail = kept.div_ceil(2).max(preferred_tail.min(kept.saturating_sub(1)));
        let head = kept - tail;
        let candidate = format!("{}…{}", &base[..offsets[head]], &base[offsets[count - tail]..]);
        if measure(&candidate) <= width {
            lo = kept;
            best = candidate;
        } else {
            hi = kept - 1;
        }
    }
    best
}

#[cfg(test)]
mod tests;
