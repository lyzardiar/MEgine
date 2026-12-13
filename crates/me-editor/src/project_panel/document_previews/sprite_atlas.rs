//! A small contact sheet of authored members. Folder expansion is scoped to the
//! entry and uses one shared budget across the entire thumbnail request.
use super::{Assets, assets::{self, ImageSource, Texture}};
use image::RgbaImage;
use me_asset::{SpriteAtlas, SpriteAtlasEntry, SpriteKey, SpriteMode};
use std::{collections::HashMap, fs, path::{Path, PathBuf}, rc::Rc};

const MAX_ATLAS_BYTES: u64 = 96 * 1024;
const MAX_AUTHOR_ENTRIES: usize = 32;
const MAX_TILES: usize = 4;
const MAX_SHEETS: usize = 8;
const MAX_FOLDERS: usize = 6;
const MAX_FOLDER_DEPTH: usize = 2;
const MAX_DIRECTORY_ENTRIES: usize = 96;

pub(super) fn decode(
    assets: &mut Assets<'_>, relative: &Path, edge: u32, cancelled: &impl Fn() -> bool,
) -> Option<RgbaImage> {
    let document = assets.atlas_document(relative)?;
    let bytes = assets::read_file(&document, MAX_ATLAS_BYTES)?;
    let text = std::str::from_utf8(&bytes).ok()?.trim_start_matches('\u{feff}');
    let atlas: SpriteAtlas = ron::Options::default().with_recursion_limit(16).from_str(text).ok()?;
    if atlas.schema_version != 1 || !matches!(atlas.max_page_size, 2048 | 4096)
        || !SpriteAtlas::is_valid_padding(atlas.padding_px) { return None; }

    let mut sample = Sample::default();
    for entry in atlas.entries.into_iter().take(MAX_AUTHOR_ENTRIES) {
        if cancelled() { return None; }
        if sample.tiles.len() == MAX_TILES { break; }
        match entry {
            SpriteAtlasEntry::Sprite { guid, path, slice_id } => {
                if guid.is_zero() { continue; }
                // A moved Sprite keeps its identity. Ambiguous IDs have no index winner.
                let hint = Path::new(&path);
                if !path.is_empty() && assets.atlas_path(hint).is_none() { continue; }
                let source = match assets.paths {
                    Some(paths) => paths.get(&guid).and_then(Option::as_deref),
                    None => Some(hint),
                };
                if let Some(relative) = source {
                    sample.add(assets, relative, Some(SpriteKey { guid, slice_id }));
                }
            }
            SpriteAtlasEntry::Folder { path } => {
                if let Some(relative) = assets.atlas_path(Path::new(&path)) {
                    sample.folder(assets, &relative, 0, cancelled);
                }
            }
        }
    }
    if cancelled() { return None; }
    compose(&sample.tiles, edge, cancelled)
}

#[derive(Default)]
struct Sample {
    sheets: HashMap<PathBuf, Option<ImageSource>>,
    tiles: Vec<(SpriteKey, Texture)>,
    directories: usize,
    entries: usize,
}

impl Sample {
    fn add(&mut self, assets: &mut Assets<'_>, relative: &Path, explicit: Option<SpriteKey>) {
        let Some(relative) = assets.atlas_path(relative) else { return };
        if !is_sprite_image(&relative) { return; }
        if !self.sheets.contains_key(&relative) {
            if self.sheets.len() == MAX_SHEETS { return; }
            let sheet = assets.atlas_sheet(&relative);
            self.sheets.insert(relative.clone(), sheet);
        }
        let Some(sheet) = self.sheets.get(&relative).and_then(Option::as_ref) else { return };
        let Some(guid) = sheet.guid else { return };
        if explicit.is_some_and(|key| key.guid != guid) || assets.paths.is_some_and(|paths|
            paths.get(&guid).and_then(Option::as_ref) != Some(&relative)
        ) { return; }
        let mut add_slice = |slice_id| {
            let key = SpriteKey { guid, slice_id };
            if self.tiles.len() == MAX_TILES || self.tiles.iter().any(|(existing, _)| *existing == key)
                || (slice_id != 0 && sheet.settings.mode != SpriteMode::Multiple) { return; }
            let size = [sheet.pixels.width(), sheet.pixels.height()];
            if let Ok(region) = sheet.settings.region(size, slice_id) {
                self.tiles.push((key, Texture { pixels: Rc::clone(&sheet.pixels), region }));
            }
        };
        if let Some(key) = explicit {
            add_slice(key.slice_id);
        } else if sheet.settings.mode == SpriteMode::Multiple {
            for slice in sheet.settings.slices.iter().take(MAX_TILES) { add_slice(slice.id); }
        } else {
            add_slice(0);
        }
    }

    fn folder(&mut self, assets: &mut Assets<'_>, relative: &Path, depth: usize, cancelled: &impl Fn() -> bool) {
        if self.directories == MAX_FOLDERS || self.entries == MAX_DIRECTORY_ENTRIES
            || self.tiles.len() == MAX_TILES || cancelled() { return; }
        self.directories += 1;
        let Some(path) = assets.atlas_folder(relative) else { return };
        let Ok(directory) = fs::read_dir(path) else { return };
        let mut children = Vec::new();
        for item in directory.take(MAX_DIRECTORY_ENTRIES - self.entries) {
            if cancelled() { return; }
            self.entries += 1;
            let Ok(item) = item else { continue };
            if !me_project::asset_entry_visible(&item) { continue; }
            let Ok(kind) = item.file_type() else { continue };
            let child = relative.join(item.file_name());
            if kind.is_dir() || (kind.is_file() && is_sprite_image(&child)) {
                children.push((kind.is_dir(), child));
            }
        }
        // Sample files in the named folder before descending into subfolders.
        children.sort_unstable();
        for (directory, child) in children {
            if cancelled() || self.tiles.len() == MAX_TILES { break; }
            if !directory {
                self.add(assets, &child, None);
            } else if depth < MAX_FOLDER_DEPTH {
                self.folder(assets, &child, depth + 1, cancelled);
            }
        }
    }
}

fn is_sprite_image(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|ext|
        ["png", "jpg", "jpeg", "tga", "webp"].iter().any(|s| ext.eq_ignore_ascii_case(s))
    )
}

fn compose(tiles: &[(SpriteKey, Texture)], edge: u32, cancelled: &impl Fn() -> bool) -> Option<RgbaImage> {
    if tiles.is_empty() || edge == 0 { return None; }
    let count = if edge == 1 { 1 } else { tiles.len() as u32 };
    let columns = count.min(2);
    let cell = edge / columns;
    let mut output = RgbaImage::new(cell * columns, cell * count.div_ceil(columns));
    // Sample only output pixels. Upscale pixel art with nearest-neighbor filtering
    // and keep every lookup inside this member's authored source rectangle.
    for (index, (_, texture)) in tiles.iter().take(count as usize).enumerate() {
        let [sx, sy, sw, sh] = texture.region.rect_px;
        let extent = sw.max(sh);
        let available = cell - 2 * (cell / 24);
        let scale = |n: u32| ((n * available + extent / 2) / extent).max(1);
        let (w, h) = (scale(sw), scale(sh));
        let left = index as u32 % columns * cell + (cell - w) / 2;
        let top = index as u32 / columns * cell + (cell - h) / 2;
        for y in 0..h {
            if cancelled() { return None; }
            let source_y = sy + (2 * y + 1) * sh / (2 * h);
            for x in 0..w {
                let source_x = sx + (2 * x + 1) * sw / (2 * w);
                output[(left + x, top + y)] = texture.pixels[(source_x, source_y)];
            }
        }
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset_db::refresh::PreviewPaths;
    use crate::project_panel::{document_previews, tests::stage};
    use image::Rgba;
    use me_asset::{AssetMeta, ImporterKind};

    const RED: [u8; 4] = [214, 15, 31, 255];
    const GREEN: [u8; 4] = [13, 206, 42, 192];

    fn sheet(root: &Path, relative: &str) -> AssetMeta {
        let file = root.join(relative);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        RgbaImage::from_fn(12, 6, |x, _| Rgba(if x < 6 { RED } else { GREEN })).save(&file).unwrap();
        let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.add_slice("red".to_owned(), [0, 0, 6, 6]).unwrap();
        meta.sprite.add_slice("green".to_owned(), [6, 0, 6, 6]).unwrap();
        meta.write(&file).unwrap();
        meta
    }

    fn atlas(root: &Path, entries: Vec<SpriteAtlasEntry>) -> PathBuf {
        let file = root.join("assets/Sample.spriteatlas.ron");
        let author = SpriteAtlas { entries, ..Default::default() };
        fs::write(&file, ron::to_string(&author).unwrap()).unwrap();
        file
    }

    fn member(meta: &AssetMeta, path: &str, slice_id: u32) -> SpriteAtlasEntry {
        SpriteAtlasEntry::Sprite { guid: meta.guid, path: path.to_owned(), slice_id }
    }

    #[test]
    fn sprite_atlas_samples_moved_slices_and_rechecks_source_and_sidecar() {
        let dir = stage();
        let root = dir.path();
        let old = "assets/old.png";
        let current = "assets/current.png";
        let meta = sheet(root, current);
        sheet(root, old);
        let path = atlas(root, vec![member(&meta, old, 2), member(&meta, old, 2), member(&meta, old, 1)]);
        assert!(document_previews::supports(&path));
        let mut index = PreviewPaths::new();
        index.insert(meta.guid, Some(PathBuf::from(current)));
        let render = |index: &PreviewPaths| document_previews::decode_indexed(root, &path, 64, Some(index), || false);
        let (image, deps) = render(&index);
        let image = image.unwrap();
        assert_eq!(image.dimensions(), (64, 32));
        assert_eq!(image[(16, 16)].0, GREEN);
        assert_eq!(image[(48, 16)].0, RED);
        assert!(!deps.changed(root));
        let current = root.join(current);
        RgbaImage::from_pixel(12, 6, Rgba([24, 52, 230, 255])).save(&current).unwrap();
        assert!(deps.changed(root));
        let (image, refreshed) = render(&index);
        assert_eq!(image.unwrap()[(16, 16)].0, [24, 52, 230, 255]);
        fs::remove_file(AssetMeta::sidecar_path(&current)).unwrap();
        assert!(refreshed.changed(root));
        let (missing, missing_deps) = render(&index);
        assert!(missing.is_none());
        meta.write(&current).unwrap();
        assert!(missing_deps.changed(root));
        index.insert(meta.guid, None);
        assert!(render(&index).0.is_none());
    }

    #[test]
    fn sprite_atlas_folder_samples_only_real_sprite_slices_and_tracks_creation() {
        let dir = stage();
        let root = dir.path();
        let folder = "assets/characters";
        let path = atlas(root, vec![SpriteAtlasEntry::Folder { path: folder.to_owned() }]);
        let render = || document_previews::decode(root, &path, 64, || false);
        let (missing, deps) = render();
        assert!(missing.is_none());
        let relative = "assets/characters/nested/sheet.png";
        let meta = sheet(root, relative);
        assert!(deps.changed(root));
        let (image, deps) = render();
        let image = image.unwrap();
        assert_eq!(image[(16, 16)].0, RED);
        assert_eq!(image[(48, 16)].0, GREEN);
        let mut changed = meta;
        changed.importer = ImporterKind::TextureNormal;
        changed.write(&root.join(relative)).unwrap();
        assert!(deps.changed(root));
        assert!(render().0.is_none());
        changed.importer = ImporterKind::Sprite;
        changed.write(&root.join(relative)).unwrap();
        let checks = std::cell::Cell::new(0);
        let interrupted = document_previews::decode(root, &path, 64, || {
            checks.set(checks.get() + 1);
            checks.get() > 20
        });
        assert!(interrupted.0.is_none());
        assert!(!root.join("Library").exists());
    }

    #[test]
    fn sprite_atlas_bounds_sheet_attempts_and_rejects_escaping_members() {
        let dir = stage();
        let root = dir.path();
        let meta = sheet(root, "assets/sheet.png");
        let mut entries: Vec<_> = (0..MAX_SHEETS).map(|i|
            member(&meta, &format!("assets/missing{i}.png"), 0)
        ).collect();
        entries.push(member(&meta, "assets/sheet.png", 1));
        let path = atlas(root, entries);
        assert!(document_previews::decode(root, &path, 64, || false).0.is_none());
        let outside = sheet(root, "outside/sheet.png");
        for path in ["outside/sheet.png", "assets/../outside/sheet.png"] {
            let path = atlas(root, vec![member(&outside, path, 1)]);
            assert!(document_previews::decode(root, &path, 64, || false).0.is_none());
        }
        let path = atlas(root, vec![member(&meta, "assets/sheet.png", u32::MAX)]);
        assert!(document_previews::decode(root, &path, 64, || false).0.is_none());
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn sprite_atlas_rejects_linked_folder_and_member() {
        let dir = stage();
        let root = dir.path();
        let meta = sheet(root, "assets/inside/sheet.png");
        let assets = root.join("assets");
        #[cfg(unix)]
        std::os::unix::fs::symlink(assets.join("inside"), assets.join("linked")).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let output = std::process::Command::new("cmd.exe")
                .args(["/d", "/c", "mklink", "/J", "linked", "inside"])
                .current_dir(me_project::cache_paths::to_display_path(&assets))
                .creation_flags(0x0800_0000).output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        }
        for entry in [
            SpriteAtlasEntry::Folder { path: "assets/linked".to_owned() },
            member(&meta, "assets/linked/sheet.png", 1),
        ] {
            let path = atlas(root, vec![entry]);
            assert!(document_previews::decode(root, &path, 64, || false).0.is_none());
        }
    }
}
