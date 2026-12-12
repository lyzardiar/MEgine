//! Project previews are paint slots with no individual render target or depth attachment.
//! Keep the file path from the displayed tree so a reordered search cannot mislabel a tile.
use super::DiskAssetEntry;
use me_gpu::{GpuDevice, wgpu};
use me_ui::{Align, PaintOutput, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

mod atlas;
pub(crate) mod occlusion;
#[cfg(test)]
mod scroll_probe;
mod cache;

// Below the color picker, Sprite browser and timeline thumbnail ranges.
const FIRST: u32 = 0x0400_0000;
const FIRST_SLICE: u32 = 0x0600_0000;
pub(crate) fn slot(id: u32) -> bool {
    (FIRST..0x0800_0000).contains(&id)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Source {
    path: PathBuf,
    crop: Option<[u32; 4]>,
}

fn supports_image(path: &Path) -> bool {
    crate::canvas_ops::image_asset(path)
        || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("tga"))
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
    occluders: Vec<me_ui::UiRect>,
    cache: cache::Cache,
    pipeline: Option<wgpu::RenderPipeline>,
    atlas: Option<atlas::Atlas>,
}

impl Renderer {
    pub(crate) fn set_project_root(&mut self, root: &Path) {
        self.cache.set_project_root(root);
    }

    pub(crate) fn collect(&mut self, tree: &UiTree, paint: &PaintOutput) {
        self.paths.clear();
        self.occluders.clear();
        if !paint.viewports.iter().any(|v| slot(v.view_id)) { return; }
        // Project is a single dock tab. All its tiles share the same host.
        let mut host_preview = paint.floating_viewports.iter().find(|&&id| slot(id)).copied();
        for (id, node) in tree.iter() {
            if let WidgetKind::ViewportSlot { view_id, title } = &node.kind && slot(*view_id) {
                if host_preview == Some(*view_id) {
                    occlusion::windows_above(tree, id, &mut self.occluders);
                    host_preview = None;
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
        let clips: HashMap<_, _> = paint.viewport_clips.iter().copied().collect();
        let floating: HashSet<_> = paint.floating_viewports.iter().copied().collect();
        let mut cells = Vec::with_capacity(self.paths.len());
        let mut fragments = occlusion::Fragments::default();
        for v in &paint.viewports {
            let Some(source) = self.paths.get(&v.view_id) else { continue };
            let clip = clips.get(&v.view_id).copied().unwrap_or(v.rect);
            let Some(scissor) = crate::compositor::scissor(clip, size) else { continue };
            let floating = floating.contains(&v.view_id);
            if floating && !self.occluders.is_empty() {
                for &piece in fragments.uncovered(scissor, &self.occluders, size) {
                    cells.push(atlas::Cell { source, rect: v.rect, scissor: piece, floating });
                }
            } else {
                cells.push(atlas::Cell { source, rect: v.rect, scissor, floating });
            }
        }
        if cells.is_empty() {
            self.cache.hide();
            self.atlas = None;
            return;
        }
        let layout = self.atlas.as_ref().map(|a| a.layout)
            .filter(|layout| layout.fits(cells.len()))
            .unwrap_or_else(|| atlas::Layout::new(cells.len(), gpu.device.limits().max_texture_dimension_2d));
        // The editor's native surfaces are RENDER_ATTACHMENT only. OffscreenCaptureTarget
        // additionally requests readback and sampling and must be complete in one frame.
        let capture = target.texture().usage().contains(wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING);
        self.cache.begin(self.revision, layout.edge);
        // All visible fragments of one tile share one cache request and one texture slot.
        let tiles = cells.chunk_by(|a,b| std::ptr::eq(a.source, b.source));
        self.cache.request_many(tiles.map(|tile| tile[0].source), capture);
        self.cache.trim();
        if self.atlas.as_ref().is_none_or(|atlas| atlas.layout != layout) {
            let pipeline = self.pipeline.get_or_insert_with(|| atlas::pipeline(gpu, format));
            self.atlas = Some(atlas::Atlas::new(gpu, format, pipeline.clone(), layout));
        }
        self.atlas.as_mut().unwrap().update(gpu, size, &cells, &self.cache, capture);
    }

    pub(crate) fn draw(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, floating: bool) {
        if let Some(atlas) = &self.atlas { atlas.draw(encoder, target, floating); }
    }
}
