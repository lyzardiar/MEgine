//! Project previews are paint slots with no individual render target or depth attachment.
//! Keep the file path from the displayed tree so a reordered search cannot mislabel a tile.
use super::DiskAssetEntry;
use me_gpu::{GpuDevice, wgpu};
use me_ui::{Align, PaintOutput, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, time::{Duration, Instant}};

pub(crate) use super::document_previews::clip::{frame_track, sample as sample_frame};
mod atlas;
pub(crate) mod occlusion;
#[cfg(test)]
mod scroll_probe;
#[cfg(test)]
mod hold_probe;
#[cfg(test)]
mod detail_probe;
#[cfg(test)]
mod clip_replay;
pub(super) mod cache;
mod detail;

// One selected material, document or font may use a 1 MiB texture, independent of grid density.
pub(crate) const DETAIL_EDGE: u32 = 512;

// Below the Inspector preview, Project tiles, color picker, Sprite Browser and timeline ranges.
const PICKER_FIRST: u32 = 0x03ff_ff00;
const PICKER_COUNT: u32 = 64;
pub(crate) const INSPECTOR_PREVIEW: u32 = 0x03ff_ffff;
const FIRST: u32 = 0x0400_0000;
const FIRST_SLICE: u32 = 0x0600_0000;
const TAB_HOLD: Duration = Duration::from_secs(2);
pub(crate) fn picker_id(index: usize) -> u32 {
    assert!(index < PICKER_COUNT as usize);
    PICKER_FIRST + index as u32
}

fn picker_slot(id: u32) -> bool {
    (PICKER_FIRST..PICKER_FIRST + PICKER_COUNT).contains(&id)
}

fn project_slot(id: u32) -> bool {
    (FIRST..0x0800_0000).contains(&id)
}

pub(crate) fn slot(id: u32) -> bool {
    id == INSPECTOR_PREVIEW || project_slot(id) || picker_slot(id)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer { Base, Floating, Popup }

fn belongs_to_popup(tree: &UiTree, mut id: UiNodeId) -> bool {
    while let Some(node) = tree.get(id) {
        if node.style.popup { return true; }
        let Some(parent) = node.parent else { break };
        id = parent;
    }
    false
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Source {
    path: PathBuf,
    crop: Option<[u32; 4]>,
}

pub(crate) fn supports_inspector(path: &Path) -> bool {
    supports_image(path) || supports_detail(path)
}

pub(crate) fn supports_detail(path: &Path) -> bool {
    me_asset::is_font_asset(path) || super::material_previews::supports(path)
        || super::document_previews::supports(path)
}

pub(crate) fn attach_inspector(tree: &mut UiTree, parent: UiNodeId, path: &Path, [x, y, w, h]: [f32; 4]) {
    let Some(title) = path.to_str() else { return };
    let preview = tree.spawn("AssetInspectorPreview::image",
        WidgetKind::ViewportSlot { view_id: INSPECTOR_PREVIEW, title: title.to_owned() }, UiStyle {
            absolute_pos: Some([x, y]), width: Some(w), height: Some(h),
            hit_test_transparent: true, ..Default::default()
        });
    tree.add_child(parent, preview);
}

pub(super) fn supports_image(path: &Path) -> bool {
    crate::canvas_ops::image_asset(path)
        || cache::supports_hdr(path)
}

pub(super) fn attach(
    tree: &mut UiTree, parent: UiNodeId, index: usize, entry: &DiskAssetEntry, size: f32, inset: f32,
) -> Option<UiNodeId> {
    if entry.is_dir || !(supports_image(&entry.path) || super::asset_previews::supports(&entry.path)) {
        return None;
    }
    let view_id = FIRST.checked_add(u32::try_from(index).ok()?).filter(|id| *id < FIRST_SLICE)?;
    spawn(tree, parent, view_id, format!("ProjItem_{index}::preview"), entry, size, inset, &entry.name)
}

pub(super) fn attach_slice(
    tree: &mut UiTree, parent: UiNodeId, row: usize, index: usize, entry: &DiskAssetEntry, slice: &me_asset::SpriteSlice,
) -> Option<UiNodeId> {
    let view_id = FIRST_SLICE.checked_add(u32::try_from(row).ok()?).filter(|id| slot(*id))?;
    // Capture the crop with this UI tree. Never look up a potentially reordered slice by row at paint time.
    let [x, y, w, h] = slice.rect_px;
    let name = format!("ProjSlice_{index}-{}::preview_{x}_{y}_{w}_{h}", slice.id);
    spawn(tree, parent, view_id, name, entry, 18.0, 0.0, &slice.name)
}

fn crop_from_name(name: &str) -> Option<[u32; 4]> {
    let mut parts = name.split_once("::preview_")?.1.split('_');
    let mut crop = [0; 4];
    for n in &mut crop { *n = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(crop)
}

fn spawn(
    tree: &mut UiTree, parent: UiNodeId, view_id: u32, name: String, entry: &DiskAssetEntry, size: f32, inset: f32, label: &str,
) -> Option<UiNodeId> {
    let preview = tree.spawn(
        name,
        WidgetKind::ViewportSlot { view_id, title: entry.path.to_str()?.to_owned() },
        UiStyle {
            absolute_pos: Some([inset, inset * 0.5]),
            width: Some(size - inset),
            height: Some(size - inset),
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.get_mut(preview).unwrap().accessible_label = Some(label.to_owned());
    tree.add_child(parent, preview);
    Some(preview)
}

#[derive(Default)]
pub(crate) struct Renderer {
    pub(crate) revision: u64,
    paths: HashMap<u32, Source>,
    ahead: Vec<Source>,
    occluders: [Vec<me_ui::UiRect>; 2],
    cache: cache::Cache,
    detail: detail::Detail,
    pipeline: Option<wgpu::RenderPipeline>,
    atlas: Option<atlas::Atlas>,
    project_hidden_since: Option<Instant>,
}

impl Renderer {
    #[cfg(test)]
    pub(crate) fn probe_queue_depth(&mut self, depth: usize) {
        assert!(matches!(depth, 12 | 16));
        self.cache.probe_depth = Some(depth);
    }

    #[cfg(test)]
    pub(crate) fn probe_disk_counts(&self) -> (usize, usize, usize) { self.cache.disk_counts() }

    #[cfg(test)]
    pub(crate) fn probe_counters(&self) -> (usize, usize, u64, usize) {
        let atlas = self.atlas.as_ref().expect("Project atlas must be visible");
        (atlas.draw_count(), atlas.last_uploads, self.cache.decoded_versions(), self.cache.pixel_bytes())
    }

    pub(crate) fn set_project_root(&mut self, root: &Path) {
        if self.cache.set_project_root(root) {
            self.detail.cache.set_project_root(root);
            self.detail.atlas = None;
            self.atlas = None;
            self.project_hidden_since = None;
            self.cache.hold_visible(false);
        }
    }

    pub(crate) fn set_disk_cache(&mut self, native: bool) {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        self.cache.set_disk_enabled(native && *ENABLED.get_or_init(|| {
            std::env::var_os("MENGINE_PROJECT_THUMB_DISK_CACHE").is_none_or(|value| value != "0")
        }));
    }

    pub(crate) fn anticipate(&mut self, state: &super::EditorState) {
        self.cache.set_preview_paths(&state.asset_refresh.preview_paths, state.asset_refresh.page_checks.as_ref());
        self.detail.cache.set_preview_paths(&state.asset_refresh.preview_paths, None);
        let clip = self.paths.get(&INSPECTOR_PREVIEW)
            .filter(|s| crate::timeline_2d_actions::is_clip(&s.path));
        let sample = clip.and_then(|s| crate::inspector_anim2d::events::preview::selected(state, &s.path));
        if clip.is_some() && sample.is_none() { self.paths.remove(&INSPECTOR_PREVIEW); }
        self.detail.cache.select_clip(sample);
        if !self.paths.keys().any(|&id| project_slot(id)) {
            self.ahead.clear();
            return;
        }
        // Reuse paths while the same rows are settling. A changed or empty window
        // (including disabled prefetch) must stop renewing old tickets this frame.
        let mut next = 0;
        super::rows::adjacent_assets(state, |entry| {
            if entry.is_dir { return; }
            if self.ahead.get(next).is_some_and(|old| old.path.as_os_str() == entry.path.as_os_str()) {
                next += 1;
            } else if supports_image(&entry.path) {
                if let Some(old) = self.ahead.get_mut(next) {
                    old.path.clone_from(&entry.path);
                } else {
                    self.ahead.push(Source { path: entry.path.clone(), crop: None });
                }
                next += 1;
            }
        });
        self.ahead.truncate(next);
    }

    pub(crate) fn collect(&mut self, tree: &UiTree, paint: &PaintOutput) {
        self.paths.clear();
        for host in &mut self.occluders { host.clear(); }
        if !paint.viewports.iter().any(|v| slot(v.view_id)) { return; }
        let mut host_preview = [
            paint.floating_viewports.iter().find(|&&id| project_slot(id)).copied(),
            paint.floating_viewports.contains(&INSPECTOR_PREVIEW).then_some(INSPECTOR_PREVIEW),
        ];
        for (id, node) in tree.iter() {
            if let WidgetKind::ViewportSlot { view_id, title } = &node.kind && slot(*view_id) {
                if picker_slot(*view_id) {
                    let path = Path::new(title);
                    if belongs_to_popup(tree, id) && path.is_absolute() {
                        self.paths.insert(*view_id, Source { path: path.to_owned(), crop: None });
                    }
                    continue;
                }
                let host = usize::from(*view_id == INSPECTOR_PREVIEW);
                if host_preview[host] == Some(*view_id) {
                    occlusion::windows_above(tree, id, &mut self.occluders[host]);
                    host_preview[host] = None;
                }
                let crop = if *view_id >= FIRST_SLICE {
                    let Some(rect) = crop_from_name(&node.name) else { continue };
                    Some(rect)
                } else { None };
                self.paths.insert(*view_id, Source { path: PathBuf::from(title), crop });
            }
        }
    }

    pub(crate) fn prepare(
        &mut self, gpu: &GpuDevice, format: wgpu::TextureFormat, paint: &PaintOutput,
        target: &wgpu::TextureView, size: [u32; 2],
    ) {
        self.prepare_atlas(gpu, format, paint, target, size, &[]);
    }

    pub(crate) fn prepare_hosts(&mut self, gpu: &GpuDevice, format: wgpu::TextureFormat, paint: &PaintOutput,
        target: &wgpu::TextureView, hosts: &[me_ui::UiRect]) {
        let size = hosts.iter().fold([0u32; 2], |[w, h], r| {
            [w.max((r.x + r.width).ceil() as u32), h.max((r.y + r.height).ceil() as u32)]
        });
        self.prepare_atlas(gpu, format, paint, target, size, hosts);
    }

    fn prepare_atlas(&mut self, gpu: &GpuDevice, format: wgpu::TextureFormat, paint: &PaintOutput,
        target: &wgpu::TextureView, size: [u32; 2], hosts: &[me_ui::UiRect]) {
        let clips: HashMap<_, _> = paint.viewport_clips.iter().copied().collect();
        let floating: HashSet<_> = paint.floating_viewports.iter().copied().collect();
        let mut cells = Vec::with_capacity(self.paths.len());
        let mut detail_cells = Vec::new();
        let mut fragments = occlusion::Fragments::default();
        let mut project_visible = false;
        for v in &paint.viewports {
            let Some(source) = self.paths.get(&v.view_id) else { continue };
            let clip = clips.get(&v.view_id).copied().unwrap_or(v.rect);
            let Some(scissor) = crate::compositor::scissor(clip, size) else { continue };
            let inspector = v.view_id == INSPECTOR_PREVIEW;
            let layer = if picker_slot(v.view_id) { Layer::Popup }
                else if floating.contains(&v.view_id) { Layer::Floating }
                else { Layer::Base };
            let covers = &self.occluders[usize::from(inspector)];
            let slots = if inspector && supports_detail(&source.path) { &mut detail_cells } else { &mut cells };
            let before = slots.len();
            if layer == Layer::Floating && !covers.is_empty() {
                for &piece in fragments.uncovered(scissor, covers, size) {
                    slots.extend(atlas::Cell::for_host(source, inspector, v.rect, piece, layer, hosts));
                }
            } else {
                slots.extend(atlas::Cell::for_host(source, inspector, v.rect, scissor, layer, hosts));
            }
            project_visible |= project_slot(v.view_id) && slots.len() > before;
        }
        // Offscreen capture has no next frame. Interactive views never wait on a decoder.
        let capture = target.texture().usage().contains(wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING);
        let status = self.detail.prepare(gpu, format, &mut self.pipeline, size, &detail_cells, self.revision, capture);
        if let Some(first) = detail_cells.first()
            // A contact sheet never represents the current playback tick.
            && !crate::timeline_2d_actions::is_clip(&first.source.path)
            && (status == detail::Status::Fallback || status == detail::Status::Pending
                && (self.cache.cached(first.source) || cells.iter().any(|cell| cell.source == first.source)))
        {
            // A grid tile can stand in while the detailed raster is pending. Never draw both
            // over the same Inspector pixels: that would change the alpha at cutout edges.
            cells.extend(detail_cells);
        }
        // Inspector and picker cells can remain visible without the Project tab.
        // Give its previous layout time to return before shrinking for those cells.
        let now = Instant::now();
        if project_visible {
            self.project_hidden_since = None;
        } else if self.atlas.is_some() && self.project_hidden_since.is_none() {
            self.project_hidden_since = Some(now);
        }
        let holding = self.project_hidden_since.is_some_and(|hidden| now.duration_since(hidden) < TAB_HOLD);
        self.cache.hold_visible(holding);
        if cells.is_empty() {
            self.cache.hide();
            if holding {
                if let Some(atlas) = self.atlas.as_mut() { atlas.clear_draws(); }
            } else {
                self.atlas = None;
            }
            return;
        }
        let layout = self.atlas.as_ref().map(|a| a.layout)
            .filter(|layout| layout.fits(cells.len()) || holding && layout.can_hold(cells.len()))
            .unwrap_or_else(|| atlas::Layout::new(cells.len(), gpu.device.limits().max_texture_dimension_2d));
        self.cache.begin(self.revision, layout.edge);
        // All visible fragments of one tile share one cache request and one texture slot.
        // Selected asset and picker requests precede Project tiles. All three share a path cache.
        let selected = self.paths.get(&INSPECTOR_PREVIEW).filter(|selected|
            cells.iter().any(|cell| std::ptr::eq(cell.source, *selected)));
        let picker = cells.iter().filter(|cell| cell.layer == Layer::Popup).map(|cell| cell.source);
        let ordinary = cells.chunk_by(|a,b| std::ptr::eq(a.source, b.source)).map(|tile| &tile[0])
            .filter(|cell| cell.layer != Layer::Popup).map(|cell| cell.source);
        self.cache.request_many(selected.into_iter().chain(picker).chain(ordinary), capture);
        if !capture { self.cache.prefetch(&self.ahead); }
        self.cache.trim();
        if self.atlas.as_ref().is_none_or(|atlas| atlas.layout != layout) {
            let pipeline = self.pipeline.get_or_insert_with(|| atlas::pipeline(gpu, format));
            self.atlas = Some(atlas::Atlas::new(gpu, format, pipeline.clone(), layout));
        }
        self.atlas.as_mut().unwrap().update(gpu, size, &cells, &self.cache, capture);
    }

    #[cfg(test)]
    pub(crate) fn draw(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, layer: Layer) {
        self.draw_host(encoder, target, 0, layer);
    }

    pub(crate) fn draw_host(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, host: usize, layer: Layer) {
        if let Some(atlas) = &self.atlas { atlas.draw(encoder, target, host, layer); }
        if let Some(atlas) = &self.detail.atlas { atlas.draw(encoder, target, host, layer); }
    }
}

#[cfg(test)]
#[test]
fn texture_picker_slots_are_disjoint_and_require_a_popup_host() {
    let ids = (0..64).map(picker_id).collect::<HashSet<_>>();
    assert_eq!(ids.len(), 64);
    assert!(ids.iter().all(|&id| slot(id) && !project_slot(id) && id != INSPECTOR_PREVIEW
        && !crate::inspector_2d::sprite_browser::slot(id) && !crate::color_picker::gpu::slot(id)
        && id < crate::timeline_2d_panel::FIRST_THUMBNAIL));

    let stage = crate::project_panel::tests::stage();
    let path = stage.path().join("assets/Picker.png");
    let mut tree = UiTree::new();
    let style = UiStyle { width: Some(120.0), height: Some(120.0), ..Default::default() };
    let root = tree.spawn("Root", WidgetKind::Panel, style.clone());
    let popup = tree.spawn("Popup", WidgetKind::Panel, UiStyle { popup: true, ..style });
    tree.add_child(root, popup);
    for (index, parent, title) in [(0, popup, path.to_str().unwrap()), (1, root, path.to_str().unwrap()), (2, popup, "Picker.png")] {
        let id = tree.spawn(format!("Item{index}"), WidgetKind::ViewportSlot { view_id: picker_id(index), title: title.into() },
            UiStyle { width: Some(12.0), height: Some(12.0), ..Default::default() });
        tree.add_child(parent, id);
    }
    tree.set_root(root);
    tree.compute_layout(120.0, 120.0);
    let mut renderer = Renderer::default();
    renderer.collect(&tree, &me_ui::UiPainter::collect(&tree));
    assert_eq!(renderer.paths.len(), 1);
    assert_eq!(renderer.paths[&picker_id(0)].path, path);
    assert!(renderer.occluders.iter().all(Vec::is_empty));
}

#[cfg(test)]
#[test]
fn inspector_and_project_share_one_visual_cache_entry() {
    let stage = crate::project_panel::tests::stage();
    let path = stage.path().join("assets/Paint.mat.ron");
    std::fs::write(&path, "(base_color:(0.8,0.2,0.1,1.0),metallic:0.0,roughness:0.45,shading_model:0)").unwrap();
    let inspector = Source { path, crop: None };
    let tile = inspector.clone();
    let mut cache = cache::Cache::default();
    cache.begin(1, 128);
    cache.request_many([&inspector, &tile].into_iter(), true);
    assert!(cache.visible(&inspector).unwrap().pixels.is_some());
    assert_eq!(cache.decoded_versions(), 1);
}

#[cfg(test)]
#[test]
fn inspector_and_project_floating_hosts_clip_independently() {
    let mut renderer = Renderer::default();
    let mut tree = UiTree::new();
    let root = tree.spawn("Root", WidgetKind::Panel, UiStyle::default());
    let rect = |x| UiStyle {
        width: Some(70.0), height: Some(64.0), absolute_pos: Some([x, 8.0]), overlay: true, ..Default::default()
    };
    let project = tree.spawn("FloatWin_1", WidgetKind::Panel, rect(8.0));
    let inspector = tree.spawn("FloatWin_2", WidgetKind::Panel, rect(40.0));
    let tile = tree.spawn("ProjectTile", WidgetKind::ViewportSlot { view_id: FIRST, title: "A.mat.ron".into() }, UiStyle::default());
    tree.add_child(project, tile);
    attach_inspector(&mut tree, inspector, Path::new("B.prefab.ron"), [0.0, 0.0, 64.0, 64.0]);
    tree.add_child(root, project);
    tree.add_child(root, inspector);
    tree.set_root(root);
    tree.compute_layout(120.0, 80.0);
    let mut paint = PaintOutput::default();
    paint.floating_viewports.extend([FIRST, INSPECTOR_PREVIEW]);
    for id in [FIRST, INSPECTOR_PREVIEW] {
        paint.viewports.push(me_ui::paint::ViewportSlotRect { view_id: id, rect: tree.get(tile).unwrap().computed_rect });
    }
    renderer.collect(&tree, &paint);
    assert_eq!(renderer.occluders[0], [tree.get(inspector).unwrap().computed_rect]);
    assert!(renderer.occluders[1].is_empty());
    assert_eq!(renderer.paths[&INSPECTOR_PREVIEW].path, Path::new("B.prefab.ron"));
}
