use crate::{
    kit,
    project_panel::thumbnails::occlusion,
    state::{EditorState, FocusPanel},
    theme_ext::pk,
};
use me_gpu::{
    BlitParams, GpuDevice, OffscreenCaptureTarget, ViewportBlitRenderer,
    wgpu::{self, naga},
};
use me_ui::{FontKind, PaintOutput, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::{
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(crate) const VIEW_ID: u32 = 319;
const GRID_ID: u32 = 320;
mod grid;
pub(crate) use grid::attach_grid_tile;

pub(crate) fn slot(id: u32) -> bool {
    matches!(id, VIEW_ID | GRID_ID)
}
const PREFIX: &str = "SurfacePreview";
const EDGE: u32 = 144;
const MAX_BYTES: u64 = 16 * 1024;
const RECHECK: Duration = Duration::from_millis(400);
const VERTEX: &str = "
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(2) uv: vec2<f32>,
};
@vertex fn vs_preview(@builtin(vertex_index) i: u32) -> VertexOut {
    let p = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return VertexOut(vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}
";

fn validate(source: &str) -> Result<(), String> {
    use naga::{Binding, Expression, ScalarKind, ShaderStage, Statement, TypeInner, VectorSize};
    if source.len() as u64 > MAX_BYTES {
        return Err("Shader source exceeds 16 KiB.".into());
    }
    let module =
        naga::front::wgsl::parse_str(source).map_err(|error| error.emit_to_string(source))?;
    let [entry] = module.entry_points.as_slice() else {
        return Err("Expected one fragment entry named fs_custom.".into());
    };
    let f = &entry.function;
    let [uv] = f.arguments.as_slice() else {
        return Err("Expected @location(2) uv: vec2<f32>.".into());
    };
    let Some(color) = &f.result else {
        return Err("Expected @location(0) vec4<f32> output.".into());
    };
    let vector = |ty, size| {
        matches!(&module.types[ty].inner,
        TypeInner::Vector { size: widths, scalar } if *widths == size && scalar.kind == ScalarKind::Float && scalar.width == 4)
    };
    if entry.name != "fs_custom"
        || entry.stage != ShaderStage::Fragment
        || !matches!(uv.binding, Some(Binding::Location { location: 2, .. }))
        || !vector(uv.ty, VectorSize::Bi)
        || !matches!(color.binding, Some(Binding::Location { location: 0, .. }))
        || !vector(color.ty, VectorSize::Quad)
    {
        return Err(
            "Use @fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32>."
                .into(),
        );
    }
    if !module.global_variables.is_empty()
        || !module.overrides.is_empty()
        || !module.functions.is_empty()
        || !f.local_variables.is_empty()
        || f.expressions.len() + module.global_expressions.len() > 256
        || module.types.len() > 64
        || module
            .types
            .iter()
            .any(|(_, ty)| !matches!(ty.inner, TypeInner::Scalar(_) | TypeInner::Vector { .. }))
        || !f
            .body
            .iter()
            .all(|stmt| matches!(stmt, Statement::Emit(_) | Statement::Return { .. }))
    {
        return Err("Preview permits at most 256 scalar/vector expressions and let values. Resources, var, calls and control flow are unavailable.".into());
    }
    if !f
        .expressions
        .iter()
        .chain(module.global_expressions.iter())
        .all(|(_, e)| {
            matches!(
                e,
                Expression::Literal(_)
                    | Expression::Constant(_)
                    | Expression::ZeroValue(_)
                    | Expression::Compose { .. }
                    | Expression::AccessIndex { .. }
                    | Expression::Splat { .. }
                    | Expression::Swizzle { .. }
                    | Expression::FunctionArgument(_)
                    | Expression::Unary { .. }
                    | Expression::Binary { .. }
                    | Expression::Select { .. }
                    | Expression::Relational { .. }
                    | Expression::Math { .. }
                    | Expression::As { .. }
            )
        })
    {
        return Err("Preview permits only scalar and vector value expressions.".into());
    }
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .map_err(|error| error.emit_to_string(source))?;
    Ok(())
}

fn bake(gpu: &GpuDevice, text: &str) -> Result<OffscreenCaptureTarget, String> {
    validate(text)?;
    let device = &gpu.device;
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let result = (|| {
        let output =
            OffscreenCaptureTarget::try_new(gpu, EDGE, EDGE).map_err(|error| error.to_string())?;
        let shader = |source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Surface preview"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Surface preview"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Surface preview"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader(VERTEX),
                entry_point: Some("vs_preview"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader(text),
                entry_point: Some("fs_custom"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: output.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Surface preview"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Surface preview"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
        Ok::<_, String>(output)
    })();
    let mut error = None;
    for scope in [internal.pop(), oom.pop(), validation.pop()] {
        if let Some(found) = pollster::block_on(scope) {
            error.get_or_insert_with(|| found.to_string());
        }
    }
    error.map_or(result, |error| Err(format!("GPU preview: {error}")))
}

pub(crate) fn supports(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wgsl"))
}

fn read(state: &EditorState, path: &Path) -> Result<(String, File), String> {
    let path = crate::inspector_panel::script_assets::safe_asset(state, &state.rel_path(path))
        .ok_or("Expected a WGSL file in this project.")?;
    let mut file =
        me_project::open_plain_file(&path, false, false).map_err(|error| error.to_string())?;
    let mut text = String::new();
    (&mut file)
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|error| format!("Could not read WGSL: {error}"))?;
    if text.len() as u64 > MAX_BYTES {
        return Err("Shader source exceeds 16 KiB.".into());
    }
    Ok((text, file))
}

#[derive(Default)]
pub(crate) struct Authoring {
    session: Option<Session>,
    grid: Option<grid::Compiled>,
}

struct Session {
    path: PathBuf,
    project: PathBuf,
    mount: PathBuf,
    live: bool,
    requested: bool,
    recheck: Option<Instant>,
    attempted: Option<Result<String, String>>,
    successful: bool,
    error: Option<String>,
}

impl Session {
    fn new(path: PathBuf, project: PathBuf, mount: PathBuf) -> Self {
        Self {
            path,
            project,
            mount,
            live: false,
            requested: false,
            recheck: None,
            attempted: None,
            successful: false,
            error: None,
        }
    }

    fn update(
        &mut self,
        gpu: &GpuDevice,
        current: &mut Option<OffscreenCaptureTarget>,
        source: Result<String, String>,
    ) {
        let result = match &source {
            Ok(text) => bake(gpu, text),
            Err(error) => Err(error.clone()),
        };
        self.attempted = Some(source);
        match result {
            Ok(image) => {
                *current = Some(image);
                self.successful = true;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }
}

fn control(action: &str, path: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{PREFIX}{action}_{:016x}", hasher.finish())
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut me_app::App) -> bool {
    if !id.starts_with(PREFIX) || id.starts_with("SurfacePreviewViewport") {
        return false;
    }
    let Some(path) = state.selected_asset.clone().filter(|path| supports(path)) else {
        return true;
    };
    if state.inspector_locked || state.script_debug.paused.is_some() {
        return true;
    }
    if id == control("Edit", &path) {
        if state
            .surface_preview
            .grid
            .as_ref()
            .is_some_and(|grid| grid.path == path)
        {
            state.surface_preview.grid = None;
        }
        state.open_asset(&path, app, None);
        return true;
    }
    let compile = id == control("Compile", &path);
    let live = id == control("Live", &path);
    if !compile && !live {
        return true;
    }
    state.focus_panel = FocusPanel::Project;
    let active = &mut state.surface_preview.session;
    if active.as_ref().is_none_or(|session| {
        session.path != path
            || session.project != state.project_root
            || session.mount != state.assets_root
    }) {
        *active = Some(Session::new(
            path,
            state.project_root.clone(),
            state.assets_root.clone(),
        ));
    }
    let session = active.as_mut().unwrap();
    if live {
        session.live = !session.live;
    }
    session.requested |= compile;
    true
}

#[derive(Default)]
pub(crate) struct Renderer {
    loaded: Option<PathBuf>,
    current: Option<OffscreenCaptureTarget>,
    blitter: Option<ViewportBlitRenderer>,
    covers: Vec<UiRect>,
    panel_path: Option<PathBuf>,
    grid: grid::Tile,
}

impl Renderer {
    pub(crate) fn collect(&mut self, tree: &UiTree, paint: &PaintOutput) {
        self.covers.clear();
        let panel = tree.iter().find(|(_, node)| {
            matches!(
                node.kind,
                WidgetKind::ViewportSlot {
                    view_id: VIEW_ID,
                    ..
                }
            )
        });
        self.panel_path = panel.and_then(|(_, node)| match &node.kind {
            WidgetKind::ViewportSlot { title, .. } => Some(PathBuf::from(title)),
            _ => None,
        });
        self.grid.collect(tree, paint);
        if paint.floating_viewports.contains(&VIEW_ID)
            && let Some((id, _)) = panel
        {
            occlusion::windows_above(tree, id, &mut self.covers);
        }
    }

    pub(crate) fn prepare(
        &mut self,
        gpu: &GpuDevice,
        state: &mut EditorState,
        format: wgpu::TextureFormat,
    ) {
        if state
            .surface_preview
            .grid
            .as_ref()
            .is_some_and(|grid| !grid.current(state))
        {
            state.surface_preview.grid = None;
        }
        self.grid
            .prepare(&state.surface_preview.grid, gpu, format, &mut self.blitter);
        if self.panel_path.is_none()
            || self.panel_path != state.selected_asset
            || state
                .surface_preview
                .session
                .as_ref()
                .is_none_or(|session| {
                    Some(&session.path) != state.selected_asset.as_ref()
                        || session.project != state.project_root
                        || session.mount != state.assets_root
                })
        {
            state.surface_preview.session = None;
            self.loaded = None;
            self.current = None;
            return;
        }
        let Some(session) = state.surface_preview.session.as_ref() else {
            return;
        };
        if !session.successful {
            self.current = None;
        }
        if !session.requested
            && (!session.live || session.recheck.is_some_and(|at| at.elapsed() < RECHECK))
        {
            return;
        }
        let path = session.path.clone();
        let (source, file) = match read(state, &path) {
            Ok((text, file)) => (Ok(text), Some(file)),
            Err(error) => (Err(error), None),
        };
        let force = session.requested;
        if !force && session.attempted.as_ref() == Some(&source) {
            state.surface_preview.session.as_mut().unwrap().recheck = Some(Instant::now());
            return;
        }
        if force
            || state
                .surface_preview
                .grid
                .as_ref()
                .is_some_and(|grid| grid.path == path)
        {
            state.surface_preview.grid = None;
            self.grid.view = None;
        }
        let session = state.surface_preview.session.as_mut().unwrap();
        if self.loaded.as_ref() != Some(&path) {
            self.current = None;
            self.loaded = Some(path.clone());
        }
        session.requested = false;
        session.recheck = Some(Instant::now());
        session.update(gpu, &mut self.current, source);
        if self.current.is_some() {
            self.blitter
                .get_or_insert_with(|| ViewportBlitRenderer::new(gpu, format));
        }
        if force
            && session.error.is_none()
            && let (Some(file), Some(Ok(text)), Some(image)) =
                (file, &session.attempted, &self.current)
        {
            state.surface_preview.grid =
                grid::Compiled::new(path, file, text.clone(), image.view.clone(), state);
        }
    }

    pub(crate) fn draw(
        &self,
        gpu: &GpuDevice,
        encoder: &mut wgpu::CommandEncoder,
        paint: &PaintOutput,
        target: &wgpu::TextureView,
        size: [u32; 2],
        floating: bool,
    ) {
        for (id, view, blitter, covers) in [
            (
                VIEW_ID,
                self.current.as_ref().map(|image| &image.view),
                self.blitter.as_ref(),
                &self.covers,
            ),
            (
                GRID_ID,
                self.grid.view.as_ref(),
                self.grid.blitter.as_ref(),
                &self.grid.covers,
            ),
        ] {
            let (Some(view), Some(blitter)) = (view, blitter) else {
                continue;
            };
            if paint.floating_viewports.contains(&id) != floating {
                continue;
            }
            let Some(slot) = paint.viewports.iter().find(|slot| slot.view_id == id) else {
                continue;
            };
            let rect = slot.rect;
            let clip = paint
                .viewport_clips
                .iter()
                .find(|(clip_id, _)| *clip_id == id)
                .map_or(rect, |(_, clip)| *clip);
            let Some(scissor) = crate::compositor::scissor(clip, size) else {
                continue;
            };
            let mut fragments = occlusion::Fragments::default();
            for &scissor in fragments.uncovered(scissor, covers, size) {
                blitter.blit_preview(
                    gpu,
                    encoder,
                    view,
                    target,
                    BlitParams {
                        dst_size: size,
                        rect_px: [rect.x, rect.y, rect.width, rect.height],
                        corner_radius: 0.0,
                    },
                    me_gpu::viewport_blit::BlitPreviewOptions {
                        scissor,
                        checker: (id == GRID_ID).then_some(true),
                    },
                );
            }
        }
    }
}

pub(crate) fn build(
    tree: &mut UiTree,
    state: &EditorState,
    path: &Path,
    width: f32,
    height: f32,
) -> UiNodeId {
    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle {
            width: Some(width),
            height: Some(height),
            pad: Some([12.0, 8.0, 12.0, 8.0]),
            gap: 5.0,
            clip_children: true,
            fill_color: pk::SIDE,
            ..Default::default()
        },
    );
    let session = state.surface_preview.session.as_ref().filter(|session| {
        session.path == path
            && session.project == state.project_root
            && session.mount == state.assets_root
    });
    let inner = (width - 24.0).max(1.0);
    let content = tree.spawn(
        "SurfacePreview::content",
        WidgetKind::Panel,
        UiStyle {
            width: Some(inner),
            absolute_pos: Some([12.0, 8.0 - state.insp_scroll.max(0.0)]),
            gap: 5.0,
            ..Default::default()
        },
    );
    tree.add_child(body, content);
    let header = kit::text(
        tree,
        "SurfacePreviewTitle",
        &path.file_name().unwrap_or_default().to_string_lossy(),
        14.0,
        pk::TEXT,
        FontKind::SansSemibold,
        Some(inner),
    );
    tree.add_child(content, header);
    let info = kit::text(
        tree,
        "SurfacePreviewInfo",
        "UV fragment preview",
        12.0,
        pk::MUTED,
        FontKind::Sans,
        Some(inner),
    );
    tree.add_child(content, info);
    for (action, label) in [
        ("Edit", "Edit WGSL"),
        ("Compile", "Compile Preview"),
        (
            "Live",
            if session.is_some_and(|s| s.live) {
                "Live Reload: On"
            } else {
                "Live Reload: Off"
            },
        ),
    ] {
        let row = kit::row(
            tree,
            format!("SurfacePreview{action}::row"),
            23.0,
            0.0,
            [0.0; 2],
        );
        let button = kit::text_btn(
            tree,
            state,
            &control(action, path),
            None,
            label,
            false,
            23.0,
            true,
            false,
            pk::TEXT,
        );
        tree.add_child(row, button);
        tree.add_child(content, row);
    }
    let status = match session {
        Some(s) if s.requested => "Compiling preview…".into(),
        Some(s) if s.error.is_some() => format!(
            "{}\n{}",
            if s.successful {
                "Showing last successful preview."
            } else {
                "No preview compiled."
            },
            s.error
                .as_deref()
                .unwrap()
                .lines()
                .take(9)
                .map(|line| line.chars().take(180).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        ),
        Some(s) if s.successful => "Compiled successfully.".into(),
        _ => "Compile to preview fs_custom. No material or scene binding.".into(),
    };
    let height = kit::wrapped_text_height(&status, 11.5, FontKind::Mono, inner).max(19.0);
    let message = tree.spawn(
        "SurfacePreviewDiagnostic",
        WidgetKind::Label {
            text: status,
            font_size: 11.5,
        },
        UiStyle {
            width: Some(inner),
            height: Some(height),
            font: FontKind::Mono,
            text_align: me_ui::TextAlign::Left,
            text_color: if session.is_some_and(|s| s.error.is_some()) {
                pk::WARN
            } else {
                pk::TEXT
            },
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.add_child(content, message);
    let size = inner.min(EDGE as f32);
    let slot = tree.spawn(
        "SurfacePreviewViewport",
        WidgetKind::ViewportSlot {
            view_id: VIEW_ID,
            title: path.to_string_lossy().into_owned(),
        },
        UiStyle {
            width: Some(size),
            height: Some(size),
            flex_shrink: 0.0,
            fill_color: pk::INPUT,
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(content, slot);
    body
}

#[cfg(test)]
mod tests;
