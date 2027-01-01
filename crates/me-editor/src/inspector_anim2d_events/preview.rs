//! Inspector-only clock. Sampling never starts a Timeline preview, binds a
//! scene entity, dispatches a marker or mutates the authored clip.
use super::{label, read_clip, sized_button, tl};
use crate::{
    inspector_panel::asset_lock::selected_preview, kit,
    project_panel::{preview_stamp::FileStamp, thumbnails},
    state::EditorState, theme_ext::pk,
};
use me_anim::anim2d::{AnimationClip2D, ClipDiagnostic2D, ClipRef, SpriteFrameRef, TrackKind2D, WrapMode2D};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{path::{Path, PathBuf}, sync::Arc, time::Instant};

pub(crate) const PLAY: &str = "ClipPreviewPlay";
pub(crate) const RAIL: &str = "ClipPreviewRail";
// 24 × 256² RGBA = 6 MiB, independent of the length of the clip.
const PAGE: usize = 24;

#[derive(Clone)]
pub(crate) struct Sample {
    pub path: PathBuf,
    pub frames: Arc<Vec<SpriteFrameRef>>,
    pub index: usize,
    pub tint: [u8; 4],
}

type Decoded = (AnimationClip2D, Vec<ClipDiagnostic2D>);

#[derive(Default)]
pub(crate) struct Session {
    path: PathBuf,
    root: PathBuf,
    stamps: (Option<FileStamp>, Option<FileStamp>),
    revision: u64,
    reference: Option<ClipRef>,
    disk: Option<Arc<Decoded>>,
    draft: Option<u64>,
    tick: f64,
    playing: Option<Instant>,
    duration: u32,
    sample_start: usize,
    sample: Option<Sample>,
}

impl Session {
    pub(crate) fn is_active(&self) -> bool {
        self.playing.is_some() || !self.path.as_os_str().is_empty()
    }
}

fn stamps(path: &Path) -> (Option<FileStamp>, Option<FileStamp>) {
    (FileStamp::observe(path), FileStamp::observe(&me_asset::AssetMeta::sidecar_path(path)))
}

pub(crate) fn selected(state: &EditorState, path: &Path) -> Option<Sample> {
    if selected_preview(state)? != path { return None; }
    let preview = state.asset_preview.clip.borrow();
    if preview.path != path || preview.root != state.project_root || preview.revision != state.asset_index_revision {
        return None;
    }
    preview.sample.clone()
}

impl Session {
    pub(super) fn open(&mut self, state: &EditorState, path: &Path) -> Option<Arc<Decoded>> {
        let stamps = stamps(path);
        if self.path != path || self.root != state.project_root || self.stamps != stamps
            || self.revision != state.asset_index_revision
        {
            *self = Self {
                path: path.to_owned(), root: state.project_root.clone(), stamps, revision: state.asset_index_revision,
                reference: stamps.0.and_then(|_| tl::clip_reference(state, path)),
                disk: stamps.0.and_then(|_| read_clip(path)).map(Arc::new),
                ..Self::default()
            };
        }
        self.disk.clone()
    }

    pub(super) fn document<'a>(&self, state: &'a EditorState) -> Option<&'a tl::History<AnimationClip2D>> {
        state.anim2d.documents.get(&self.reference.as_ref()?.guid)
    }

    fn advance(&mut self, clip: &AnimationClip2D, now: Instant) {
        let Some(last) = self.playing else { return };
        self.playing = Some(now);
        self.tick += now.saturating_duration_since(last).as_secs_f64() * f64::from(clip.ticks_per_second);
        let end = f64::from(clip.duration_ticks);
        if self.tick >= end {
            if clip.wrap_mode == WrapMode2D::Loop { self.tick %= end; }
            else { self.tick = end; self.playing = None; }
        }
    }

    pub(crate) fn input(&mut self, state: &EditorState, tree: &UiTree, x: f32, play: bool) -> Option<PathBuf> {
        let path = selected_preview(state)?;
        if self.path != path || self.root != state.project_root || self.stamps != stamps(path)
            || self.revision != state.asset_index_revision || self.draft != self.document(state).map(tl::History::revision)
            || self.duration == 0
        { return None; }
        let rail = tree.iter().find_map(|(_, node)| (node.name == RAIL).then_some(node))?;
        if rail.accessible_label.as_deref()? != path.to_str()? { return None; }
        let end = f64::from(self.duration);
        if play {
            if self.playing.take().is_none() {
                if self.tick >= end { self.tick = 0.0; }
                self.playing = Some(Instant::now());
            }
            return None;
        }
        self.playing = None;
        let r = rail.computed_rect;
        self.tick = (f64::from(((x - r.x) / r.width.max(1.0)).clamp(0.0, 1.0)) * end).round();
        Some(path.to_owned())
    }

    pub(super) fn build(&mut self, tree: &mut UiTree, state: &EditorState, parent: UiNodeId,
        clip: &AnimationClip2D, width: f32, height: f32, timeline: bool)
    {
        let draft = self.document(state).map(tl::History::revision);
        if self.draft != draft || self.duration != clip.duration_ticks {
            self.tick = 0.0;
            self.playing = None;
            self.draft = draft;
            self.duration = clip.duration_ticks;
            self.sample = None;
        }
        let last = self.sample.take();
        if width < 96.0 || self.duration == 0 { return; }
        self.advance(clip, Instant::now());
        let tick = self.tick.floor() as u32;
        let origin = if timeline { "Timeline" } else { "File" };
        if let Some(track) = thumbnails::frame_track(clip)
            && let Some((frame, tint)) = thumbnails::sample_frame(clip, track, self.tick)
            && let TrackKind2D::SpriteFrame { keys } | TrackKind2D::ImageFrame { keys } = &track.kind
        {
            let index = keys.partition_point(|k| k.tick <= tick).saturating_sub(1);
            let start = index / PAGE * PAGE;
            // Opening another clip or changing its disk stamp resets the whole
            // session. The same page can be reused across scrubs and UI frames.
            let mut current = last.filter(|s| self.sample_start == start && s.frames.contains(&frame)).unwrap_or_else(|| {
                let mut page = Vec::new();
                for key in keys.iter().skip(start).take(PAGE) {
                    if !page.contains(&key.value) { page.push(key.value.clone()); }
                }
                Sample { path: self.path.clone(), frames: Arc::new(page), index: 0, tint: [255; 4] }
            });
            if let Some(i) = current.frames.iter().position(|value| value == &frame) {
                self.sample_start = start;
                current.index = i;
                current.tint = tint.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                self.sample = Some(current);
            }
            let caption = format!("{origin} · {:?} #{} · {}/{}", track.kind.property(), track.slot, index + 1, keys.len());
            label(tree, parent, "ClipPreview::track", &caption, pk::MUTED, width);
            let h = (height * 0.35).clamp(72.0, width.clamp(72.0, 256.0));
            let area = tree.spawn("ClipPreviewBox", WidgetKind::Panel, UiStyle {
                width: Some(width), height: Some(h), flex_shrink: 0.0, clip_children: true,
                fill_color: pk::EDITOR, ..Default::default()
            });
            tree.add_child(parent, area);
            let pending = kit::text(tree, "ClipPreview::status", "Loading or unavailable", 10.5, pk::MUTED, FontKind::Sans, Some(width));
            let style = tree.get(pending).unwrap().style;
            tree.set_style(pending, UiStyle { height: Some(h), text_align: TextAlign::Center, ..style });
            tree.add_child(area, pending);
            thumbnails::attach_inspector(tree, area, &self.path, [0.0, 0.0, width, h]);
        } else {
            label(tree, parent, "ClipPreview::track", &format!("{origin} · Keys / Events"), pk::MUTED, width);
        }
        let row = kit::row(tree, "ClipPreviewControls", 22.0, 6.0, [0.0; 2]);
        tree.add_child(parent, row);
        sized_button(tree, state, row, PLAY, if self.playing.is_some() { "Pause" } else { "Play" }, pk::INFO, 56.0);
        let time = if width < 166.0 { format!("T{tick}") } else { format!("T{tick} / {}  {:.2}s", self.duration, self.tick / f64::from(clip.ticks_per_second)) };
        label(tree, row, "ClipPreview::tick", &time, pk::HI, width - 62.0);
        let rail = tree.spawn(RAIL, WidgetKind::Panel, UiStyle {
            width: Some(width), height: Some(26.0), flex_shrink: 0.0, clip_children: true,
            fill_color: pk::INPUT, corner_radius: 3.0, ..Default::default()
        });
        tree.get_mut(rail).unwrap().accessible_label = Some(self.path.to_string_lossy().into_owned());
        tree.add_child(parent, rail);
        let mut mark = |name: &str, tick: u32, y: f32, w: f32, h: f32, color| {
            let x = ((tick as f32 / self.duration as f32) * width - w * 0.5).clamp(0.0, width - w);
            let node = tree.spawn(name, WidgetKind::Panel, UiStyle {
                absolute_pos: Some([x, y]), width: Some(w), height: Some(h), fill_color: color,
                hit_test_transparent: true, ..Default::default()
            });
            tree.add_child(rail, node);
        };
        // Collapse overlapping ticks by screen column, including long motion-only clips.
        for (events, ticks) in [
            (false, clip.tracks.iter().flat_map(|t| t.kind.key_ticks()).collect::<Vec<_>>()),
            (true, clip.events.iter().map(|e| e.tick).collect()),
        ] {
            let mut occupied = vec![false; width.ceil() as usize + 1];
            for tick in ticks {
                let column = (tick as f32 / self.duration as f32 * width) as usize;
                if column >= occupied.len() || std::mem::replace(&mut occupied[column], true) { continue; }
                if events { mark("ClipPreview::event", tick, 15.0, 5.0, 7.0, pk::IC_LIGHT); }
                else { mark("ClipPreview::key", tick, 4.0, 3.0, 8.0, pk::INFO); }
            }
        }
        mark("ClipPreview::head", tick, 0.0, 2.0, 26.0, pk::HI);
    }
}


#[cfg(test)]
#[test]
fn clip_inspector_clock_stops_at_end_loops_and_preserves_fractional_ticks() {
    use std::time::Duration;
    let start = Instant::now();
    let mut clip = AnimationClip2D { ticks_per_second: 10, duration_ticks: 20, ..Default::default() };
    let mut session = Session { playing: Some(start), ..Default::default() };
    session.advance(&clip, start + Duration::from_millis(250));
    assert_eq!(session.tick, 2.5);
    session.advance(&clip, start + Duration::from_secs(3));
    assert_eq!(session.tick, 20.0);
    assert!(session.playing.is_none());
    clip.wrap_mode = WrapMode2D::Loop;
    session.playing = Some(start);
    session.advance(&clip, start + Duration::from_millis(4250));
    assert_eq!(session.tick, 2.5);
    session.playing = None;
    session.advance(&clip, start + Duration::from_secs(5));
    assert_eq!(session.tick, 2.5);
}
