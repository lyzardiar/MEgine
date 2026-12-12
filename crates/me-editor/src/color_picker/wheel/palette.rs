//! User color swatches share the Editor's user settings directory.

use std::{collections::BTreeSet, fs, path::PathBuf};

pub(super) const PAGE_SIZE: usize = 8;
const MAX_SWATCHES: usize = 96;

pub(super) struct Palette {
    pub colors: Vec<[f32; 4]>,
    pub selected: BTreeSet<usize>,
    pub page: usize,
    path: Option<PathBuf>,
}

impl Default for Palette {
    fn default() -> Self {
        #[cfg(not(test))]
        let path = Some(crate::external_projects::user_settings_dir().join("color-swatches.ron"));
        #[cfg(test)]
        let path = None;
        Self::load(path)
    }
}

impl Palette {
    fn load(path: Option<PathBuf>) -> Self {
        let mut colors: Vec<[f32; 4]> = path.as_ref().and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| ron::from_str(&text).ok()).unwrap_or_default();
        colors.retain(|color| color.iter().all(|c| (0.0..=1.0).contains(c)));
        colors.truncate(MAX_SWATCHES);
        Self { colors, selected: BTreeSet::new(), page: 0, path }
    }

    pub(super) fn last_page(&self) -> usize { self.colors.len().saturating_sub(1) / PAGE_SIZE }
    pub(super) fn clear_selection(&mut self) { self.selected.clear(); }

    fn publish(&mut self, next: Vec<[f32; 4]>) -> Result<(), &'static str> {
        if let Some(path) = &self.path {
            let parent = path.parent().ok_or("Swatch settings unavailable.")?;
            fs::create_dir_all(parent).map_err(|_| "Could not save swatches.")?;
            me_project::atomic_ron(path, &next, true).map_err(|_| "Could not save swatches.")?;
        }
        self.colors = next;
        Ok(())
    }

    pub(super) fn add(&mut self, color: [f32; 4]) -> Result<(), &'static str> {
        if !color.iter().all(|c| (0.0..=1.0).contains(c)) {
            return Err("Swatches require RGBA values from 0 to 1.");
        }
        let index = if let Some(index) = self.colors.iter().position(|&saved| saved == color) {
            index
        } else {
            if self.colors.len() == MAX_SWATCHES { return Err("Swatch library is full."); }
            let index = self.colors.len();
            let mut next = self.colors.clone();
            next.push(color);
            self.publish(next)?;
            index
        };
        self.page = index / PAGE_SIZE;
        self.clear_selection();
        self.selected.insert(index);
        Ok(())
    }

    /// Select multiple swatches for deletion without applying them to the object.
    pub(super) fn select(&mut self, index: usize, additive: bool) -> Option<[f32; 4]> {
        let color = *self.colors.get(index)?;
        if additive {
            if !self.selected.remove(&index) { self.selected.insert(index); }
            None
        } else {
            self.clear_selection();
            self.selected.insert(index);
            Some(color)
        }
    }

    pub(super) fn remove_selected(&mut self) -> Result<(), &'static str> {
        if self.selected.is_empty() { return Ok(()); }
        let next = self.colors.iter().copied().enumerate().filter_map(|(index, color)|
            (!self.selected.contains(&index)).then_some(color)).collect();
        self.publish(next)?;
        self.page = self.page.min(self.last_page());
        self.clear_selection();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_swatches_reload_with_alpha_and_batch_delete() {
        let folder = std::env::temp_dir().join(format!("me-editor-palette-{}", me_project::unique_id().unwrap()));
        let path = folder.join("swatches.ron");
        let mut palette = Palette::load(Some(path.clone()));
        let colors = [[0.0, 0.5, 1.0, 0.25], [0.5; 4], [1.0; 4]];
        for color in colors { palette.add(color).unwrap(); }
        let mut palette = Palette::load(Some(path.clone()));
        assert_eq!(palette.colors, colors);
        assert_eq!(palette.select(0, false), Some(colors[0]));
        assert_eq!(palette.select(2, true), None);
        palette.remove_selected().unwrap();
        assert_eq!(Palette::load(Some(path.clone())).colors, [colors[1]]);
        fs::remove_file(path).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}
