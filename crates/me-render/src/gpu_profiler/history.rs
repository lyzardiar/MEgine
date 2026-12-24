use crate::gpu_profiler_stats::{GpuFrameReport, GpuWindowStats, GPU_PROFILER_WINDOW, window_stats};
use me_gpu::MAX_TIMESTAMP_PASSES;

pub const GPU_PROFILER_HISTORY: usize = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TargetViewport { Scene, #[default] Game, Player }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuDropReason { SlotExhausted, ReadbackAborted, AnomalousCounterDelta }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuNotSampled { NoTargetDraw, FrameDebuggerCapture }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameGpuState { Pending, Ready(GpuFrameReport), Dropped(GpuDropReason), NotSampled(GpuNotSampled) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuPassCategory { Shadow3D, Opaque3D, PostFx3D, GizmoOverlay, ComputeVfx, Light2D, World2D, CanvasUi }

impl GpuPassCategory {
    pub(crate) fn of(label: &str, compute: bool) -> Self {
        if compute { return Self::ComputeVfx; }
        if label.starts_with("shadow_") { return Self::Shadow3D; }
        if label == "forward_pbr_pass" { return Self::Opaque3D; }
        if label.contains("skybox") || label.contains("gizmo") { return Self::GizmoOverlay; }
        if label.starts_with("lightmap_") { return Self::Light2D; }
        if label == "canvas_overlay_2d" { return Self::CanvasUi; }
        if label.ends_with("_2d") || label.contains("pixel_perfect") { return Self::World2D; }
        Self::PostFx3D
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GpuPassTiming {
    Pending,
    Measured { start_tick: u64, end_tick: u64, gpu_ms: f64 },
    UnsupportedOnBackend,
    Truncated,
    Unavailable,
}

/// Inline storage for the renderer's short pass labels, including indexed shadow passes.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct GpuPassLabel { bytes: [u8; 96], len: u8 }

impl GpuPassLabel {
    pub(crate) fn new(label: &str) -> Self {
        let len = label.floor_char_boundary(label.len().min(96));
        let mut bytes = [0; 96];
        bytes[..len].copy_from_slice(&label.as_bytes()[..len]);
        Self { bytes, len: len as u8 }
    }

    pub fn as_str(&self) -> &str { std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap() }
}

impl std::fmt::Debug for GpuPassLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.as_str().fmt(f) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuPassSample {
    pub pass_index: u32,
    pub label: GpuPassLabel,
    pub submit_label: &'static str,
    pub graph_node: Option<me_gpu::graph::GraphNodeId>,
    pub category: GpuPassCategory,
    pub timing: GpuPassTiming,
}

impl GpuPassSample {
    pub fn gpu_ms(&self) -> Option<f64> {
        match self.timing { GpuPassTiming::Measured { gpu_ms, .. } => Some(gpu_ms), _ => None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuFrameIdentity {
    pub frame_no: u64,
    pub device_generation: u64,
    pub session_epoch: u64,
    pub target: TargetViewport,
}

#[derive(Debug)]
pub struct ProfilerFrameSample {
    pub identity: GpuFrameIdentity,
    pub gpu_state: FrameGpuState,
    pub passes: Vec<GpuPassSample>,
    pub culled_passes: usize,
    pub culled_nodes: Vec<GpuPassLabel>,
}

use std::sync::Mutex;

pub(super) struct History {
    rows: Box<[ProfilerFrameSample]>,
    first_frame: Option<u64>,
    last_frame: Option<u64>,
    revision: u64,
    cached_total: Mutex<Option<(u64, GpuWindowStats)>>,
    cached_label: Mutex<Option<(u64, String, bool, GpuWindowStats)>>,
}

impl History {
    pub fn new() -> Self {
        Self {
            rows: (0..GPU_PROFILER_HISTORY).map(|_| ProfilerFrameSample {
                identity: GpuFrameIdentity { frame_no: 0, device_generation: 0, session_epoch: 0, target: TargetViewport::Game },
                gpu_state: FrameGpuState::Pending, culled_passes: 0, culled_nodes: Vec::new(),
                passes: Vec::with_capacity(MAX_TIMESTAMP_PASSES as usize + 2),
            }).collect(),
            first_frame: None,
            last_frame: None,
            revision: 0,
            cached_total: Mutex::new(None),
            cached_label: Mutex::new(None),
        }
    }

    pub fn clear(&mut self) {
        self.first_frame = None;
        self.last_frame = None;
        self.mark_dirty();
    }

    pub fn mark_dirty(&mut self) { self.revision = self.revision.wrapping_add(1); }

    fn index(frame_no: u64) -> usize { (frame_no % GPU_PROFILER_HISTORY as u64) as usize }

    fn contains(&self, frame_no: u64) -> bool {
        self.first_frame.zip(self.last_frame).is_some_and(|(first, last)| (first..=last).contains(&frame_no))
    }

    pub fn frame(&self, frame_no: u64) -> Option<&ProfilerFrameSample> {
        let row = &self.rows[Self::index(frame_no)];
        let newest = &self.rows[Self::index(self.last_frame?)];
        (self.contains(frame_no) && row.identity.frame_no == frame_no && row.identity.session_epoch == newest.identity.session_epoch).then_some(row)
    }

    pub fn frame_mut(&mut self, frame_no: u64) -> Option<&mut ProfilerFrameSample> {
        self.frame(frame_no)?;
        Some(&mut self.rows[Self::index(frame_no)])
    }

    pub fn push(&mut self, identity: GpuFrameIdentity, state: FrameGpuState) -> Option<&mut ProfilerFrameSample> {
        let frame_no = identity.frame_no;
        if self.last_frame.is_some_and(|last| last >= frame_no) { return None; }
        let mut dirty = matches!(state, FrameGpuState::Ready(_) | FrameGpuState::Dropped(_));
        if !dirty && let (Some(prev_first_kept), Some(prev_last)) = (self.first_frame, self.last_frame) {
            let prev_win = prev_last.saturating_sub((GPU_PROFILER_WINDOW - 1) as u64);
            let new_win = frame_no.saturating_sub((GPU_PROFILER_WINDOW - 1) as u64);
            if new_win > prev_win {
                if frame_no.saturating_sub(prev_last) >= GPU_PROFILER_HISTORY as u64 {
                    dirty = true;
                } else {
                    let start = prev_win.max(prev_first_kept);
                    let end = new_win.min(prev_last.saturating_add(1));
                    dirty = (start..end).any(|f| {
                        self.frame(f).is_some_and(|r| matches!(r.gpu_state, FrameGpuState::Ready(_) | FrameGpuState::Dropped(_)))
                    });
                }
            }
        }
        let cutoff = frame_no.saturating_sub((GPU_PROFILER_HISTORY - 1) as u64);
        self.first_frame = Some(self.first_frame.unwrap_or(frame_no).max(cutoff));
        self.last_frame = Some(frame_no);
        if dirty { self.mark_dirty(); }
        let row = &mut self.rows[Self::index(frame_no)];
        row.identity = identity;
        row.gpu_state = state;
        row.passes.clear();
        row.culled_passes = 0;
        row.culled_nodes.clear();
        Some(row)
    }

    pub fn frames(&self) -> impl DoubleEndedIterator<Item = &ProfilerFrameSample> {
        self.first_frame.zip(self.last_frame).into_iter().flat_map(|(first, last)| first..=last).filter_map(|frame| self.frame(frame))
    }

    pub fn window(&self, label: Option<&str>) -> GpuWindowStats {
        self.window_matching(label, false)
    }

    pub fn window_matching(&self, label: Option<&str>, prefix: bool) -> GpuWindowStats {
        let rev = self.revision;
        match label {
            None => {
                if let Ok(cache) = self.cached_total.lock() && let Some((cached_rev, stats)) = *cache && cached_rev == rev {
                    return stats;
                }
                let stats = self.compute_window_matching(None, false);
                if let Ok(mut cache) = self.cached_total.lock() { *cache = Some((rev, stats)); }
                stats
            }
            Some(text) => {
                if let Ok(cache) = self.cached_label.lock()
                    && let Some((cached_rev, cached_label, cached_prefix, stats)) = cache.as_ref()
                    && *cached_rev == rev && *cached_prefix == prefix && cached_label.as_str() == text
                {
                    return *stats;
                }
                let stats = self.compute_window_matching(Some(text), prefix);
                if let Ok(mut cache) = self.cached_label.lock() { *cache = Some((rev, text.to_owned(), prefix, stats)); }
                stats
            }
        }
    }

    pub fn window_cached_mut(&mut self, label: Option<&str>) -> GpuWindowStats {
        let rev = self.revision;
        match label {
            None => {
                if let Some((cached_rev, stats)) = *self.cached_total.get_mut().unwrap_or_else(|e| e.into_inner())
                    && cached_rev == rev
                {
                    return stats;
                }
                let stats = self.compute_window_matching(None, false);
                *self.cached_total.get_mut().unwrap_or_else(|e| e.into_inner()) = Some((rev, stats));
                stats
            }
            Some(text) => {
                if let Some((cached_rev, cached_label, cached_prefix, stats)) = self.cached_label.get_mut().unwrap_or_else(|e| e.into_inner()).as_ref()
                    && *cached_rev == rev && !*cached_prefix && cached_label.as_str() == text
                {
                    return *stats;
                }
                let stats = self.compute_window_matching(Some(text), false);
                *self.cached_label.get_mut().unwrap_or_else(|e| e.into_inner()) = Some((rev, text.to_owned(), false, stats));
                stats
            }
        }
    }

    fn compute_window_matching(&self, label: Option<&str>, prefix: bool) -> GpuWindowStats {
        let mut samples = [0.0; GPU_PROFILER_WINDOW];
        let (mut valid, mut ready, mut dropped) = (0, 0, 0);
        let last = self.last_frame.unwrap_or(0);
        let first = last.saturating_sub((GPU_PROFILER_WINDOW - 1) as u64);
        for row in self.frames().rev().take_while(|row| row.identity.frame_no >= first) {
            match row.gpu_state {
                FrameGpuState::Ready(report) => {
                    ready += 1;
                    let value = if let Some(label) = label {
                        row.passes.iter().filter(|pass| if prefix { pass.label.as_str().starts_with(label) } else { pass.label.as_str() == label })
                            .filter_map(GpuPassSample::gpu_ms).reduce(|a, b| a + b)
                    } else { report.gpu_frame_span_ms };
                    if let Some(value) = value { samples[valid] = value; valid += 1; }
                }
                FrameGpuState::Dropped(_) => dropped += 1,
                _ => {}
            }
        }
        window_stats(&mut samples[..valid], ready, dropped)
    }
}
