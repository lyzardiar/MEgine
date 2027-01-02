//! Opt-in native main-thread scopes within the Profiler's measured redraw phases.

use crate::tool_state::CpuStage;
use me_app::Stage;
use std::{cell::RefCell, time::{Duration, Instant}};

#[path = "profiler_workers.rs"]
pub(crate) mod workers;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Scope {
    FontWatch,
    GameInput,
    Pointer,
    PublishInput,
    AdvanceEditor,
    CanvasReference,
    Workspace,
    HierarchyPanel,
    InspectorPanel,
    ProjectPanel,
    ProfilerBuild,
    WorkspaceLayout,
    Paint,
    WidgetPaint,
    ThumbnailCollect,
    SurfaceCollect,
    GameSlot,
    PrepareViewportScenes,
    ModelSync,
    TextureSync,
    ProjectMaps,
    Navigation,
    CollectViews,
    CanvasPrepare,
    LodRefresh,
    LodProfilerBuild,
    PrimarySurfaceWait,
    FloatingSurfaceWait,
    ThumbnailPrepare,
    InspectorFocus,
    AppFirst,
    AppInput,
    AppFixedUpdate,
    AppScriptUpdate,
    AppPhysics,
    AppAnimation,
    AppPostUpdate,
    AppRenderExtract,
    AppLast,
}

pub(crate) struct ScopeInfo {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) stage: CpuStage,
    pub(crate) parent: Option<Scope>,
}

impl ScopeInfo {
    pub(crate) fn parent_id(&self) -> &'static str {
        self.parent.map_or(self.stage.id(), |parent| parent.info().id)
    }
}

pub(crate) const SCOPE_COUNT: usize = 39;

impl Scope {
    pub(crate) const ALL: [Self; SCOPE_COUNT] = [
        Self::FontWatch, Self::GameInput, Self::Pointer, Self::PublishInput, Self::AdvanceEditor, Self::CanvasReference,
        Self::Workspace, Self::HierarchyPanel, Self::InspectorPanel, Self::ProjectPanel,
        Self::ProfilerBuild, Self::WorkspaceLayout, Self::Paint, Self::WidgetPaint, Self::ThumbnailCollect,
        Self::SurfaceCollect, Self::GameSlot, Self::PrepareViewportScenes, Self::ModelSync, Self::TextureSync,
        Self::ProjectMaps, Self::Navigation, Self::CollectViews, Self::CanvasPrepare, Self::LodRefresh, Self::LodProfilerBuild,
        Self::PrimarySurfaceWait, Self::FloatingSurfaceWait, Self::ThumbnailPrepare, Self::InspectorFocus,
        Self::AppFirst, Self::AppInput, Self::AppFixedUpdate, Self::AppScriptUpdate, Self::AppPhysics,
        Self::AppAnimation, Self::AppPostUpdate, Self::AppRenderExtract, Self::AppLast,
    ];

    fn for_app_stage(stage: Stage) -> Self {
        match stage {
            Stage::First => Self::AppFirst,
            Stage::Input => Self::AppInput,
            Stage::FixedUpdate => Self::AppFixedUpdate,
            Stage::ScriptUpdate => Self::AppScriptUpdate,
            Stage::Physics => Self::AppPhysics,
            Stage::Animation => Self::AppAnimation,
            Stage::PostUpdate => Self::AppPostUpdate,
            Stage::RenderExtract => Self::AppRenderExtract,
            Stage::Last => Self::AppLast,
        }
    }

    pub(crate) fn info(self) -> ScopeInfo {
        use Scope::*;
        let (id, name, stage, parent) = match self {
            FontWatch => ("FontWatch", "Refresh font assets", CpuStage::Update, None),
            GameInput => ("GameInput", "Game input dispatch", CpuStage::Update, None),
            Pointer => ("Pointer", "Route pointer events", CpuStage::Update, Some(GameInput)),
            PublishInput => ("PublishInput", "Publish Game input", CpuStage::Update, Some(GameInput)),
            AdvanceEditor => ("AdvanceEditor", "Editor / Play advance", CpuStage::Update, None),
            CanvasReference => ("CanvasReference", "Refresh Canvas reference", CpuStage::Ui, None),
            Workspace => ("Workspace", "Workspace build", CpuStage::Ui, None),
            HierarchyPanel => ("HierarchyPanel", "Hierarchy panel build", CpuStage::Ui, Some(Workspace)),
            InspectorPanel => ("InspectorPanel", "Inspector panel build", CpuStage::Ui, Some(Workspace)),
            ProjectPanel => ("ProjectPanel", "Project panel build", CpuStage::Ui, Some(Workspace)),
            ProfilerBuild => ("ProfilerBuild", "Profiler panel build", CpuStage::Ui, Some(Workspace)),
            WorkspaceLayout => ("WorkspaceLayout", "Workspace layout", CpuStage::Ui, Some(Workspace)),
            InspectorFocus => ("InspectorFocus", "Inspector focus and tab order", CpuStage::Ui, Some(Workspace)),
            Paint => ("Paint", "Collect UI paint", CpuStage::Ui, None),
            WidgetPaint => ("WidgetPaint", "Widget paint and text", CpuStage::Ui, Some(Paint)),
            ThumbnailCollect => ("ThumbnailCollect", "Collect thumbnails", CpuStage::Ui, Some(Paint)),
            SurfaceCollect => ("SurfaceCollect", "Collect Inspector previews", CpuStage::Ui, Some(Paint)),
            GameSlot => ("GameSlot", "Sync Game viewport", CpuStage::Ui, None),
            PrepareViewportScenes => ("PrepareViewportScenes", "Prepare viewport scenes", CpuStage::PrepareViews, None),
            ModelSync => ("ModelSync", "Sync model bindings", CpuStage::PrepareViews, Some(PrepareViewportScenes)),
            TextureSync => ("TextureSync", "Sync material textures", CpuStage::PrepareViews, Some(PrepareViewportScenes)),
            ProjectMaps => ("ProjectMaps", "Sync project maps", CpuStage::PrepareViews, Some(PrepareViewportScenes)),
            Navigation => ("Navigation", "Refresh navigation", CpuStage::PrepareViews, Some(PrepareViewportScenes)),
            CollectViews => ("CollectViews", "Collect active views", CpuStage::PrepareViews, Some(PrepareViewportScenes)),
            CanvasPrepare => ("CanvasPrepare", "Prepare Canvas", CpuStage::PrepareViews, Some(PrepareViewportScenes)),
            LodRefresh => ("LodRefresh", "Rebuild LOD Inspector", CpuStage::PrepareViews, None),
            LodProfilerBuild => ("LodProfilerBuild", "Profiler panel build", CpuStage::PrepareViews, Some(LodRefresh)),
            PrimarySurfaceWait => ("PrimarySurfaceWait", "Primary surface wait", CpuStage::Acquire, None),
            FloatingSurfaceWait => ("FloatingSurfaceWait", "Floating surface wait", CpuStage::Acquire, None),
            ThumbnailPrepare => ("ThumbnailPrepare", "Prepare thumbnails", CpuStage::EncodeSubmit, None),
            AppFirst => ("AppFirst", "First", CpuStage::Update, Some(AdvanceEditor)),
            AppInput => ("AppInput", "Input", CpuStage::Update, Some(AdvanceEditor)),
            AppFixedUpdate => ("AppFixedUpdate", "FixedUpdate", CpuStage::Update, Some(AdvanceEditor)),
            AppScriptUpdate => ("AppScriptUpdate", "ScriptUpdate", CpuStage::Update, Some(AdvanceEditor)),
            AppPhysics => ("AppPhysics", "Physics", CpuStage::Update, Some(AdvanceEditor)),
            AppAnimation => ("AppAnimation", "Animation", CpuStage::Update, Some(AdvanceEditor)),
            AppPostUpdate => ("AppPostUpdate", "PostUpdate", CpuStage::Update, Some(AdvanceEditor)),
            AppRenderExtract => ("AppRenderExtract", "RenderExtract", CpuStage::Update, Some(AdvanceEditor)),
            AppLast => ("AppLast", "Last", CpuStage::Update, Some(AdvanceEditor)),
        };
        ScopeInfo { id, name, stage, parent }
    }
}

impl std::fmt::Display for crate::tool_state::CpuStageTimes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (stage, ms) in self.stages() { write!(f, "{}={ms:.4} ", stage.id())?; }
        for scope in Scope::ALL {
            if let Some(Sample { ms, calls }) = self.details.get(scope) { write!(f, "{}={ms:.4}/{calls} ", scope.info().id)?; }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    pub(crate) ms: f32,
    pub(crate) calls: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct Details([Option<Sample>; SCOPE_COUNT]);

impl Default for Details {
    fn default() -> Self { Self([None; SCOPE_COUNT]) }
}

impl Details {
    pub(crate) fn get(&self, scope: Scope) -> Option<Sample> { self.0[scope as usize] }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn set(&mut self, scope: Scope, ms: f32, calls: u32) {
        self.0[scope as usize] = Some(Sample { ms, calls });
    }
}

struct State {
    stage: Option<CpuStage>,
    scope: Option<Scope>,
    spans: [(Duration, u32); SCOPE_COUNT],
}

thread_local! {
    static ACTIVE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Owns the capture until the redraw succeeds or exits early.
pub(crate) struct Capture(bool);

impl Capture {
    pub(crate) fn begin() -> Option<Self> {
        ACTIVE.with(|current| {
            let mut current = current.borrow_mut();
            if current.is_some() { return None; }
            *current = Some(State { stage: Some(CpuStage::Update), scope: None, spans: [(Duration::ZERO, 0); SCOPE_COUNT] });
            Some(Self(true))
        })
    }

    pub(crate) fn next_stage(&self, completed: CpuStage) {
        ACTIVE.with(|current| {
            if let Some(active) = current.borrow_mut().as_mut() {
                debug_assert!(active.scope.is_none());
                active.stage = CpuStage::ALL.get(completed as usize + 1).copied();
            }
        });
    }

    pub(crate) fn finish(mut self) -> Details {
        self.0 = false;
        ACTIVE.with(|current| {
            let active = current.take().expect("active CPU redraw capture");
            debug_assert!(active.scope.is_none());
            Details(active.spans.map(|(duration, calls)| (calls > 0).then(|| Sample {
                ms: duration.as_secs_f32() * 1000.0,
                calls,
            })))
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if self.0 { ACTIVE.with(|current| { current.take(); }); }
    }
}

pub(crate) struct ScopeTimer {
    scope: Scope,
    started: Option<Instant>,
}

pub(crate) fn scope(scope: Scope) -> Option<ScopeTimer> { enter(scope, Instant::now) }

pub(crate) fn app_stage_scope(stage: Stage) -> Option<ScopeTimer> { scope(Scope::for_app_stage(stage)) }

pub(crate) fn measure<T>(scope_id: Scope, work: impl FnOnce() -> T) -> T {
    let _scope = scope(scope_id);
    work()
}

/// Shares a single pair of clock reads between the CPU capture and the caller's trace.
pub(crate) fn measure_with_timestamps<T>(scope_id: Scope, trace: bool, work: impl FnOnce() -> T) -> (T, Option<(Instant, Instant)>) {
    let mut timer = scope(scope_id);
    let start = timer.as_ref().and_then(|timer| timer.started).or_else(|| trace.then(Instant::now));
    let result = work();
    let interval = start.map(|start| {
        let end = Instant::now();
        if let Some(timer) = &mut timer { timer.finish_at(end); }
        (start, end)
    });
    (result, if trace { interval } else { None })
}

fn enter(scope: Scope, now: impl FnOnce() -> Instant) -> Option<ScopeTimer> {
    ACTIVE.with(|current| {
        let mut current = current.borrow_mut();
        let current = current.as_mut()?;
        let info = scope.info();
        if current.stage != Some(info.stage) || current.scope != info.parent { return None; }
        current.scope = Some(scope);
        Some(ScopeTimer { scope, started: Some(now()) })
    })
}

impl ScopeTimer {
    fn finish_at(&mut self, end: Instant) {
        let Some(started) = self.started.take() else { return };
        ACTIVE.with(|current| {
            if let Some(active) = current.borrow_mut().as_mut() {
                debug_assert_eq!(active.scope, Some(self.scope));
                let (duration, calls) = &mut active.spans[self.scope as usize];
                *duration += end.duration_since(started);
                *calls += 1;
                active.scope = self.scope.info().parent;
            }
        });
    }
}

impl Drop for ScopeTimer {
    fn drop(&mut self) {
        if self.started.is_some() { self.finish_at(Instant::now()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_state::{CpuStageTimer, ProfilerFrameSample};

    #[test]
    fn profiler_cpu_scope_indices_and_trace_follow_the_recorded_tree() {
        assert_eq!((Scope::AdvanceEditor as usize, Scope::ThumbnailPrepare as usize), (4, 28));
        let mut ids = std::collections::HashSet::new();
        for (index, scope) in Scope::ALL.into_iter().enumerate() {
            assert_eq!(index, scope as usize);
            let info = scope.info();
            if let Some(parent) = info.parent {
                assert_eq!(parent.info().stage, info.stage);
                assert!(ids.contains(info.parent_id()));
            }
            assert!(ids.insert(info.id));
        }
        let start = Instant::now();
        let mut frame = CpuStageTimer::new_native(start);
        let mut input = enter(Scope::GameInput, || start).unwrap();
        enter(Scope::PublishInput, || start).unwrap().finish_at(start + Duration::from_millis(2));
        input.finish_at(start + Duration::from_millis(3));
        frame.finish_stage(CpuStage::Update, start + Duration::from_millis(4));
        let trace = frame.finish().to_string();
        assert!(trace.contains("Update=4.0000 ") && trace.contains("GameInput=3.0000/1 ") && trace.contains("PublishInput=2.0000/1 "));
        assert!(!trace.contains("Pointer="));
    }

    #[test]
    fn profiler_cpu_app_stages_record_play_and_edit_under_advance_editor() {
        let mut app = me_app::App::new();
        app.world.resource_mut::<me_app::Time>().fixed_dt = 0.0625;
        assert!(enter(Scope::AppFirst, || panic!("disabled scope read the clock")).is_none());
        for edit in [false, true] {
            let capture = Capture::begin().unwrap();
            assert!(enter(Scope::AppFirst, || panic!("app scope requires AdvanceEditor")).is_none());
            measure(Scope::AdvanceEditor, || {
                if edit { app.tick_edit_only_with_scopes(app_stage_scope); }
                else { app.tick_with_scopes(0.125, app_stage_scope); }
            });
            let details = capture.finish();
            assert_eq!(details.get(Scope::AdvanceEditor).unwrap().calls, 1);
            for scope in &Scope::ALL[Scope::AppFirst as usize..] {
                assert_eq!(scope.info().parent_id(), "AdvanceEditor");
                let expected = match (edit, scope) {
                    (_, Scope::AppPostUpdate | Scope::AppRenderExtract) => Some(1),
                    (false, Scope::AppFixedUpdate) => Some(2),
                    (false, _) => Some(1),
                    (true, _) => None,
                };
                assert_eq!(details.get(*scope).map(|sample| sample.calls), expected, "{scope:?}");
            }
        }
    }

    #[test]
    fn profiler_cpu_scopes_accumulate_observed_calls_without_double_counting_redraw() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(enter(Scope::GameInput, || panic!("disabled scope read the clock")).is_none());
        let mut frame = CpuStageTimer::new_native(start);
        assert!(enter(Scope::Workspace, || panic!("scope opened in the wrong phase")).is_none());
        frame.finish_stage(CpuStage::Update, at(2));
        assert!(enter(Scope::ProjectPanel, || panic!("scope opened without a parent")).is_none());
        for (begin, end) in [(3, 7), (8, 10)] {
            let mut workspace = enter(Scope::Workspace, || at(begin)).unwrap();
            let mut project = enter(Scope::ProjectPanel, || at(begin)).unwrap();
            project.finish_at(at(begin + 1));
            workspace.finish_at(at(end));
        }
        frame.finish_stage(CpuStage::Ui, at(12));
        let info = ProfilerFrameSample::new(1, frame.finish(), Default::default());
        assert_eq!(info.total_ms, 12.0);
        let workspace = info.times.details.get(Scope::Workspace).unwrap();
        let project = info.times.details.get(Scope::ProjectPanel).unwrap();
        assert_eq!((workspace.ms, workspace.calls, project.ms, project.calls), (6.0, 2, 2.0, 2));
        assert!(info.times.details.get(Scope::WorkspaceLayout).is_none());
        assert!(enter(Scope::GameInput, || panic!("capture already finished")).is_none());
    }

    #[test]
    fn profiler_cpu_frame_phases_preserve_stage_totals_and_count_observed_calls() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut frame = CpuStageTimer::new_native(start);
        frame.finish_stage(CpuStage::Update, at(2));
        assert!(enter(Scope::ProfilerBuild, || panic!("Profiler build requires Workspace")).is_none());
        let mut workspace = enter(Scope::Workspace, || at(3)).unwrap();
        enter(Scope::ProfilerBuild, || at(4)).unwrap().finish_at(at(6));
        workspace.finish_at(at(7));
        frame.finish_stage(CpuStage::Ui, at(8));
        let mut lod = enter(Scope::LodRefresh, || at(9)).unwrap();
        assert!(enter(Scope::ProfilerBuild, || panic!("Workspace build belongs to the UI phase")).is_none());
        enter(Scope::LodProfilerBuild, || at(10)).unwrap().finish_at(at(11));
        lod.finish_at(at(12));
        frame.finish_stage(CpuStage::PrepareViews, at(13));
        enter(Scope::PrimarySurfaceWait, || at(14)).unwrap().finish_at(at(17));
        for (begin, end) in [(18, 20), (21, 25)] {
            enter(Scope::FloatingSurfaceWait, || at(begin)).unwrap().finish_at(at(end));
        }
        frame.finish_stage(CpuStage::Acquire, at(26));
        let sample = ProfilerFrameSample::new(1, frame.finish(), Default::default());
        assert_eq!(sample.total_ms, 26.0);
        assert_eq!(sample.times.stage_ms(CpuStage::Acquire), Some(13.0));
        for (scope, parent, ms, calls) in [
            (Scope::ProfilerBuild, "Workspace", 2.0, 1),
            (Scope::LodProfilerBuild, "LodRefresh", 1.0, 1),
            (Scope::PrimarySurfaceWait, "Acquire", 3.0, 1),
            (Scope::FloatingSurfaceWait, "Acquire", 6.0, 2),
        ] {
            assert_eq!(scope.info().parent_id(), parent);
            let detail = sample.times.details.get(scope).unwrap();
            assert_eq!((detail.ms, detail.calls), (ms, calls));
        }
        assert!(sample.times.details.get(Scope::WorkspaceLayout).is_none());
    }

    #[test]
    fn profiler_cpu_scope_shares_trace_timestamps() {
        let capture = Capture::begin().unwrap();
        capture.next_stage(CpuStage::PrepareViews);
        let (result, timestamps) = measure_with_timestamps(Scope::PrimarySurfaceWait, true, || 7);
        assert_eq!(result, 7);
        let (start, end) = timestamps.unwrap();
        let detail = capture.finish().get(Scope::PrimarySurfaceWait).unwrap();
        assert_eq!((detail.ms, detail.calls), (end.duration_since(start).as_secs_f32() * 1000.0, 1));
    }

    #[test]
    fn profiler_cpu_scopes_release_capture_on_early_redraw_return() {
        let frame = CpuStageTimer::new_native(Instant::now());
        assert!(Capture::begin().is_none());
        measure(Scope::GameInput, || {});
        drop(frame);
        let next = Capture::begin().unwrap();
        assert!(next.finish().get(Scope::GameInput).is_none());
    }
}
