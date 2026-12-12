//! Project previews are paint slots with no individual render target or depth attachment.
//! Keep the file path from the displayed tree so a reordered search cannot mislabel a tile.
use super::DiskAssetEntry;
use me_gpu::{GpuDevice, wgpu};
use me_ui::{Align, PaintOutput, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{collections::HashMap, path::PathBuf};

mod atlas;
mod cache;

// Below the color picker, Sprite browser and timeline thumbnail ranges.
const FIRST: u32 = 0x0400_0000;
pub(crate) fn slot(id: u32) -> bool {
    (FIRST..0x0800_0000).contains(&id)
}

pub(super) fn attach(
    tree: &mut UiTree, parent: UiNodeId, index: usize, entry: &DiskAssetEntry, size: f32, inset: f32,
) -> Option<UiNodeId> {
    if entry.is_dir || !(crate::canvas_ops::image_asset(&entry.path) || super::asset_previews::supports(&entry.path)) {
        return None;
    }
    let view_id = FIRST.checked_add(u32::try_from(index).ok()?).filter(|id| slot(*id))?;
    let preview = tree.spawn(
        format!("ProjItem_{index}::preview"),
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
    tree.get_mut(preview).unwrap().accessible_label = Some(entry.name.clone());
    tree.add_child(parent, preview);
    Some(preview)
}

#[derive(Default)]
pub(crate) struct Renderer {
    pub(crate) revision: u64,
    paths: HashMap<u32, PathBuf>,
    cache: cache::Cache,
    pipeline: Option<wgpu::RenderPipeline>,
    atlas: Option<atlas::Atlas>,
}

impl Renderer {
    pub(crate) fn collect(&mut self, tree: &UiTree, paint: &PaintOutput) {
        self.paths.clear();
        if !paint.viewports.iter().any(|v| slot(v.view_id)) { return; }
        for (_, node) in tree.iter() {
            if let WidgetKind::ViewportSlot { view_id, title } = &node.kind && slot(*view_id) {
                self.paths.insert(*view_id, PathBuf::from(title));
            }
        }
    }

    pub(crate) fn prepare(
        &mut self, gpu: &GpuDevice, format: wgpu::TextureFormat, paint: &PaintOutput,
        target: &wgpu::TextureView, size: [u32; 2],
    ) {
        let cells: Vec<_> = paint.viewports.iter().filter_map(|v| {
            let path = self.paths.get(&v.view_id)?;
            let clip = paint.viewport_clips.iter().find(|(id, _)| *id == v.view_id).map_or(v.rect, |(_, clip)| *clip);
            let scissor = crate::compositor::scissor(clip, size)?;
            Some(atlas::Cell { path, rect: v.rect, scissor, floating: paint.floating_viewports.contains(&v.view_id) })
        }).collect();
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
        for cell in &cells { self.cache.request(cell.path, capture); }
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
