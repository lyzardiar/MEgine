//! Commercial-grade Shader Inspector summary card, Blackboard reflection, WGSL view, and Material creation.
use super::{EDGE, VIEW_ID, control, is_subgraph_path};
use crate::{kit, project_panel::preview_stamp::FileStamp, state::EditorState, theme_ext::{pk, with_alpha}};
use me_asset::{
    MaterialAsset, MaterialBlendMode, MaterialCullMode, MaterialDepthCompare,
    MaterialPropertyValue, ShadingModel,
    surface_shader::{
        BlendMode, CompileStats, CullMode, DepthCompare, GraphKeyword, GraphProperty,
        GraphPropertyKind, Program, RenderState,
        graph::{Kind, compile_graph_detailed, read_graph_with},
    },
};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{io::Read, path::{Path, PathBuf}};

const MAX_INSPECT_BYTES: u64 = 256 * 1024;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum InspectorPreviewMode {
    #[default]
    Uv,
    LitSphere,
}

#[derive(Clone, Debug)]
pub(super) struct ShaderSummary {
    pub(super) target: &'static str,
    pub(super) render_state: RenderState,
    pub(super) stats: Option<CompileStats>,
    pub(super) properties: Vec<GraphProperty>,
    pub(super) keywords: Vec<GraphKeyword>,
    pub(super) source: String,
    pub(super) error: Option<String>,
    pub(super) is_graph: bool,
}

pub(super) struct CachedShaderSummary {
    path: PathBuf,
    stamp: Option<FileStamp>,
    pub(super) summary: ShaderSummary,
}

pub(super) fn load_shader_summary(state: &EditorState, path: &Path) -> ShaderSummary {
    let observed = FileStamp::observe(path);
    if let Some(cached) = state.surface_preview.shader_summary.borrow().as_ref()
        && cached.path == path
        && cached.stamp == observed
        && observed.is_some()
    {
        return cached.summary.clone();
    }
    let summary = analyze_shader_file(&state.project_root, path);
    if observed.is_some() {
        *state.surface_preview.shader_summary.borrow_mut() = Some(CachedShaderSummary {
            path: path.to_owned(),
            stamp: observed,
            summary: summary.clone(),
        });
    }
    summary
}

pub(super) fn analyze_shader_file(project_root: &Path, path: &Path) -> ShaderSummary {
    let mut text = String::new();
    let read_res = me_project::open_plain_file(path, false, false).and_then(|file| {
        file.take(MAX_INSPECT_BYTES + 1).read_to_string(&mut text)?;
        Ok(())
    });
    if let Err(err) = read_res {
        return ShaderSummary {
            target: "Unreadable",
            render_state: RenderState::default(),
            stats: None,
            properties: Vec::new(),
            keywords: Vec::new(),
            source: String::new(),
            error: Some(err.to_string()),
            is_graph: false,
        };
    }
    if text.len() as u64 > MAX_INSPECT_BYTES {
        return ShaderSummary {
            target: "Oversized",
            render_state: RenderState::default(),
            stats: None,
            properties: Vec::new(),
            keywords: Vec::new(),
            source: String::new(),
            error: Some("Shader source exceeds 256 KiB.".into()),
            is_graph: false,
        };
    }
    analyze_shader_source(Some(project_root), &text)
}

pub(super) fn analyze_shader_source(project_root: Option<&Path>, text: &str) -> ShaderSummary {
    let has_marker = text.trim_start_matches('\u{feff}').starts_with("// me-surface-graph ");
    if !has_marker {
        let (stats, error) = match Program::compile_cached(text) {
            Ok(prog) => (prog.stats(), None),
            Err(err) => (None, Some(err)),
        };
        return ShaderSummary {
            target: "Custom WGSL",
            render_state: RenderState::default(),
            stats,
            properties: Vec::new(),
            keywords: Vec::new(),
            source: text.to_owned(),
            error,
            is_graph: false,
        };
    }

    let index = project_root.and_then(|root| me_asset::surface_shader::Index::scan(root).ok());
    let resolver = index.as_ref().map(|i| i as &dyn me_asset::surface_shader::graph::SubGraphResolver);
    let graph = match read_graph_with(text, resolver) {
        Ok(Some(g)) => g,
        Ok(None) => {
            return ShaderSummary {
                target: "Custom WGSL",
                render_state: RenderState::default(),
                stats: None,
                properties: Vec::new(),
                keywords: Vec::new(),
                source: text.to_owned(),
                error: None,
                is_graph: false,
            };
        }
        Err(err) => {
            // Fall back to parsing the JSON header directly so Inspector can still display metadata.
            let fallback = parse_header_json(text);
            return ShaderSummary {
                target: fallback.as_ref().map_or("Surface Graph", graph_target),
                render_state: fallback.as_ref().map_or_else(RenderState::default, |g| g.render_state.clone()),
                stats: None,
                properties: fallback.as_ref().map_or_else(Vec::new, |g| g.properties.clone()),
                keywords: fallback.map_or_else(Vec::new, |g| g.keywords),
                source: text.to_owned(),
                error: Some(err),
                is_graph: true,
            };
        }
    };

    let target = graph_target(&graph);
    let (stats, error) = if resolver.is_some()
        && graph.nodes.iter().any(|n| matches!(n.kind, Kind::SubGraph(_)))
    {
        match compile_graph_detailed(&graph, resolver) {
            Ok(compiled) => (compiled.program.stats(), None),
            Err(diag) => (None, Some(format_diag(&diag))),
        }
    } else {
        match Program::compile_cached(text) {
            Ok(prog) => (prog.stats(), None),
            Err(_) => match compile_graph_detailed(&graph, resolver) {
                Ok(compiled) => (compiled.program.stats(), None),
                Err(diag) => (None, Some(format_diag(&diag))),
            },
        }
    };

    ShaderSummary {
        target,
        render_state: graph.render_state.clone(),
        stats,
        properties: graph.properties,
        keywords: graph.keywords,
        source: text.to_owned(),
        error,
        is_graph: true,
    }
}

fn format_diag(diag: &me_asset::surface_shader::GraphDiagnostic) -> String {
    match (diag.node_id, diag.port) {
        (Some(id), Some(port)) => format!("[Node #{id} · Port #{port}] {}", diag.message),
        (Some(id), None) => format!("[Node #{id}] {}", diag.message),
        _ => diag.message.clone(),
    }
}

fn parse_header_json(source: &str) -> Option<me_asset::surface_shader::graph::Graph> {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let first = text.lines().next()?;
    let rest = first.strip_prefix("// me-surface-graph ")?;
    let (_, json) = rest.split_once(' ')?;
    serde_json::from_str(json).ok()
}

fn graph_target(graph: &me_asset::surface_shader::graph::Graph) -> &'static str {
    if graph.nodes.iter().any(|n| n.kind == Kind::Pbr) {
        "PBR Lit"
    } else if graph.nodes.iter().any(|n| n.kind == Kind::Unlit) {
        "Unlit"
    } else {
        "Tint"
    }
}

fn prop_type_label(kind: &GraphPropertyKind) -> &'static str {
    match kind {
        GraphPropertyKind::Float(_) => "Float",
        GraphPropertyKind::Range { .. } => "Range",
        GraphPropertyKind::Vec2(_) => "Vec2",
        GraphPropertyKind::Vec3(_) => "Vec3",
        GraphPropertyKind::Vec4(_) => "Vec4",
        GraphPropertyKind::Color(_) => "Color",
        GraphPropertyKind::HdrColor { .. } => "HDR",
        GraphPropertyKind::Bool(_) => "Bool",
    }
}

fn prop_default_label(kind: &GraphPropertyKind) -> String {
    match kind {
        GraphPropertyKind::Float(v) => format!("{v:.2}"),
        GraphPropertyKind::Range { value, min, max, .. } => format!("{value:.2} [{min:.1}..{max:.1}]"),
        GraphPropertyKind::Vec2([x, y]) => format!("({x:.2}, {y:.2})"),
        GraphPropertyKind::Vec3([x, y, z]) => format!("({x:.2}, {y:.2}, {z:.2})"),
        GraphPropertyKind::Vec4([x, y, z, w]) | GraphPropertyKind::Color([x, y, z, w]) => {
            format!("({x:.2}, {y:.2}, {z:.2}, {w:.2})")
        }
        GraphPropertyKind::HdrColor { color: [r, g, b], intensity } => {
            format!("({r:.2}, {g:.2}, {b:.2})×{intensity:.1}")
        }
        GraphPropertyKind::Bool(b) => if *b { "true".into() } else { "false".into() },
    }
}

pub(super) fn create_material_from_shader(state: &mut EditorState, shader_path: &Path) -> Result<PathBuf, String> {
    if state.is_playing {
        return Err("Stop Play mode before creating a material.".into());
    }
    let summary = load_shader_summary(state, shader_path);
    let rel = state.rel_path(shader_path).replace('\\', "/");
    let mut mat = MaterialAsset::default();
    mat.shading_model = if summary.target == "Unlit" { ShadingModel::Unlit } else { ShadingModel::Pbr };
    mat.surface_shader = Some(rel);
    mat.blend_mode = match summary.render_state.blend {
        BlendMode::Opaque => MaterialBlendMode::Opaque,
        BlendMode::AlphaBlend => MaterialBlendMode::AlphaBlend,
        BlendMode::Premultiplied => MaterialBlendMode::Premultiplied,
        BlendMode::Additive => MaterialBlendMode::Additive,
        BlendMode::Multiply => MaterialBlendMode::Multiply,
    };
    mat.cull_mode = match summary.render_state.cull {
        CullMode::Back => MaterialCullMode::Back,
        CullMode::Front => MaterialCullMode::Front,
        CullMode::None => MaterialCullMode::None,
    };
    mat.depth_write = Some(summary.render_state.depth_write);
    mat.depth_compare = match summary.render_state.depth_compare {
        DepthCompare::Less => MaterialDepthCompare::Less,
        DepthCompare::LessEqual => MaterialDepthCompare::LessEqual,
        DepthCompare::Equal => MaterialDepthCompare::Equal,
        DepthCompare::Greater => MaterialDepthCompare::Greater,
        DepthCompare::GreaterEqual => MaterialDepthCompare::GreaterEqual,
        DepthCompare::NotEqual => MaterialDepthCompare::NotEqual,
        DepthCompare::Always => MaterialDepthCompare::Always,
        DepthCompare::Never => MaterialDepthCompare::Never,
    };
    mat.render_queue = summary.render_state.render_queue;
    mat.alpha_cutoff = summary.render_state.alpha_cutoff;
    mat.keywords = summary.keywords.iter().filter(|k| k.default_enabled).map(|k| k.name.clone()).collect();
    for prop in &summary.properties {
        let value = match prop.kind {
            GraphPropertyKind::Float(v) | GraphPropertyKind::Range { value: v, .. } => MaterialPropertyValue::Float(v),
            GraphPropertyKind::Vec2(v) => MaterialPropertyValue::Vec2(v),
            GraphPropertyKind::Vec3(v) => MaterialPropertyValue::Vec3(v),
            GraphPropertyKind::Vec4(v) => MaterialPropertyValue::Vec4(v),
            GraphPropertyKind::Color(v) => MaterialPropertyValue::Color(v),
            GraphPropertyKind::HdrColor { color, intensity } => MaterialPropertyValue::HdrColor { color, intensity },
            GraphPropertyKind::Bool(b) => MaterialPropertyValue::Bool(b),
        };
        mat.properties.insert(prop.name.clone(), value);
    }
    let ron = mat.to_ron_pretty().map_err(|e| e.to_string())?;
    let stem = shader_path.file_stem().and_then(|s| s.to_str()).unwrap_or("Material");
    let parent = shader_path.parent().unwrap_or(&state.assets_root);
    let mut target = parent.join(format!("{stem}.mmat.ron"));
    let mut idx = 1;
    while target.exists() {
        target = parent.join(format!("{stem}_{idx}.mmat.ron"));
        idx += 1;
    }
    std::fs::write(&target, ron).map_err(|e| format!("Could not write material: {e}"))?;
    state.refresh_assets();
    state.log("INFO", &format!("Created material {}", state.rel_path(&target)));
    Ok(target)
}

fn badge_pill(tree: &mut UiTree, parent: UiNodeId, name: &str, text: &str, color: [f32; 4]) {
    let w = (text.len() as f32 * 6.5 + 14.0).clamp(44.0, 180.0);
    let pill = tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            width: Some(w),
            height: Some(19.0),
            fill_color: with_alpha(color, 0.18),
            border_color: with_alpha(color, 0.55),
            border_width: 1.0,
            corner_radius: 4.0,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.add_child(parent, pill);
    let lbl = tree.spawn(
        format!("{name}::text"),
        WidgetKind::Label { text: text.to_owned(), font_size: 10.5 },
        UiStyle {
            width: Some(w),
            height: Some(19.0),
            font: FontKind::SansSemibold,
            text_color: color,
            text_align: TextAlign::Center,
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(pill, lbl);
}

pub(super) fn build_shader_inspector(
    tree: &mut UiTree,
    state: &EditorState,
    path: &Path,
    content: UiNodeId,
    inner: f32,
    session_live: bool,
    session_requested: bool,
    session_successful: bool,
    session_error: Option<&str>,
) {
    if is_subgraph_path(path) {
        super::graph::ext_ui::build_inspector(tree, state, path, content, inner, session_error);
        return;
    }
    let summary = load_shader_summary(state, path);

    let title_row = kit::row(tree, "SurfacePreviewTitleRow", 24.0, 6.0, [0.0; 2]);
    let header = kit::text_grow(
        tree,
        "SurfacePreviewTitle",
        &path.file_name().unwrap_or_default().to_string_lossy(),
        14.0,
        pk::TEXT,
        FontKind::SansSemibold,
    );
    tree.add_child(title_row, header);
    let (badge_text, badge_color) = if session_requested {
        ("Compiling…".to_owned(), pk::ACCENT)
    } else if session_error.is_some() || summary.error.is_some() {
        ("Error".to_owned(), pk::ERR)
    } else if let Some(s) = summary.stats {
        (format!("OK · {} µs", s.compile_us), pk::OK)
    } else if session_successful {
        ("OK".to_owned(), pk::OK)
    } else {
        ("Ready".to_owned(), pk::MUTED)
    };
    badge_pill(tree, title_row, "SurfacePreviewStatusBadge", &badge_text, badge_color);
    tree.add_child(content, title_row);

    let subtitle = if summary.is_graph {
        format!("{} Surface Graph", summary.target)
    } else {
        "UV fragment preview".into()
    };
    let info = kit::text(tree, "SurfacePreviewInfo", &subtitle, 12.0, pk::MUTED, FontKind::Sans, Some(inner));
    tree.add_child(content, info);

    // Keep exact legacy control rows & button IDs for full test compatibility.
    for (action, label) in [
        ("Graph", "Open Graph"),
        ("Edit", "Edit WGSL"),
        ("Compile", "Compile Preview"),
        ("Live", if session_live { "Live Reload: On" } else { "Live Reload: Off" }),
    ] {
        let row = kit::row(tree, format!("SurfacePreview{action}::row"), 23.0, 0.0, [0.0; 2]);
        let button = kit::text_btn(tree, state, &control(action, path), None, label, false, 23.0, true, false, pk::TEXT);
        tree.add_child(row, button);
        tree.add_child(content, row);
    }

    // Extended commercial quick actions row.
    let extra_row = kit::row(tree, "SurfacePreviewExtra::row", 23.0, 4.0, [0.0; 2]);
    let mat_btn = kit::text_btn(tree, state, &control("Material", path), None, "Create Material", false, 23.0, true, false, pk::TEXT);
    let wgsl_btn = kit::text_btn(
        tree,
        state,
        &control("InspectWgsl", path),
        None,
        if state.surface_preview.inspector_show_wgsl { "Hide WGSL" } else { "Inspect WGSL" },
        false,
        23.0,
        true,
        state.surface_preview.inspector_show_wgsl,
        pk::TEXT,
    );
    tree.add_child(extra_row, mat_btn);
    tree.add_child(extra_row, wgsl_btn);
    tree.add_child(content, extra_row);

    // Summary Card (RenderState, CompileStats, Blackboard properties, Keywords).
    if summary.is_graph || summary.stats.is_some() {
        let rs = &summary.render_state;
        let mut lines = vec![
            format!("Target: {}", summary.target),
            format!(
                "State: {} · Cull {} · Depth {} · {} · Q{} · Cut {:.2}",
                rs.blend.label(),
                rs.cull.label(),
                if rs.depth_write { "On" } else { "Off" },
                rs.depth_compare.label(),
                rs.render_queue,
                rs.alpha_cutoff,
            ),
        ];
        if let Some(s) = summary.stats {
            lines.push(format!(
                "Stats: {} nodes · {} folded · {} CSE · {} tex · {} ALU · {} µs",
                s.reachable_nodes, s.folded_constants, s.cse_hits, s.texture_samples, s.estimated_alu, s.compile_us
            ));
        }
        if !summary.properties.is_empty() {
            lines.push(format!("Properties ({}):", summary.properties.len()));
            for prop in &summary.properties {
                let grp = if prop.group.is_empty() { String::new() } else { format!(" [{}]", prop.group) };
                lines.push(format!(
                    "  {} : {} = {}{}",
                    prop.name,
                    prop_type_label(&prop.kind),
                    prop_default_label(&prop.kind),
                    grp
                ));
            }
        }
        if !summary.keywords.is_empty() {
            let kws: Vec<String> = summary.keywords.iter()
                .map(|k| format!("{}={}", k.name, if k.default_enabled { "on" } else { "off" }))
                .collect();
            lines.push(format!("Keywords: {}", kws.join(", ")));
        }
        let card_text = lines.join("\n");
        let card_h = kit::wrapped_text_height(&card_text, 10.5, FontKind::Mono, inner - 14.0).max(24.0) + 12.0;
        let card = tree.spawn(
            "SurfacePreviewSummaryCard",
            WidgetKind::Panel,
            UiStyle {
                width: Some(inner),
                height: Some(card_h),
                pad: Some([7.0, 6.0, 7.0, 6.0]),
                fill_color: pk::INPUT,
                border_color: pk::LINE,
                border_width: 1.0,
                corner_radius: 4.0,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let lbl = tree.spawn(
            "SurfacePreviewSummaryText",
            WidgetKind::Label { text: card_text, font_size: 10.5 },
            UiStyle {
                width: Some((inner - 14.0).max(1.0)),
                height: Some((card_h - 12.0).max(1.0)),
                font: FontKind::Mono,
                text_align: TextAlign::Left,
                text_color: pk::TEXT,
                ..Default::default()
            },
        );
        tree.add_child(card, lbl);
        tree.add_child(content, card);
    }

    // Complete diagnostics view (no 9-line x 180-char hard truncation).
    let active_error = session_error.or(summary.error.as_deref());
    let status = if session_requested {
        "Compiling preview…".into()
    } else if let Some(err) = active_error {
        format!(
            "{}\n{}",
            if session_successful { "Showing last successful preview." } else { "No preview compiled." },
            err
        )
    } else if session_successful {
        "Compiled successfully.".into()
    } else {
        "Compile to preview fs_custom. Select this file under Custom Surface Shader on a Mesh Renderer.".into()
    };
    let diag_h = kit::wrapped_text_height(&status, 11.5, FontKind::Mono, inner).max(19.0);
    let message = tree.spawn(
        "SurfacePreviewDiagnostic",
        WidgetKind::Label { text: status, font_size: 11.5 },
        UiStyle {
            width: Some(inner),
            height: Some(diag_h),
            font: FontKind::Mono,
            text_align: TextAlign::Left,
            text_color: if active_error.is_some() { pk::WARN } else { pk::TEXT },
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.add_child(content, message);

    if state.surface_preview.inspector_show_wgsl && !summary.source.is_empty() {
        let snippet: String = summary.source.lines().take(40).collect::<Vec<_>>().join("\n");
        let wh = kit::wrapped_text_height(&snippet, 10.0, FontKind::Mono, inner - 12.0).max(24.0) + 10.0;
        let box_id = tree.spawn(
            "SurfacePreviewWgslBox",
            WidgetKind::Panel,
            UiStyle {
                width: Some(inner),
                height: Some(wh),
                pad: Some([6.0, 5.0, 6.0, 5.0]),
                fill_color: pk::MENU_BAR,
                border_color: pk::LINE,
                border_width: 1.0,
                corner_radius: 4.0,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let code_lbl = tree.spawn(
            "SurfacePreviewWgslCode",
            WidgetKind::Label { text: snippet, font_size: 10.0 },
            UiStyle {
                width: Some((inner - 12.0).max(1.0)),
                height: Some((wh - 10.0).max(1.0)),
                font: FontKind::Mono,
                text_align: TextAlign::Left,
                text_color: pk::MUTED,
                ..Default::default()
            },
        );
        tree.add_child(box_id, code_lbl);
        tree.add_child(content, box_id);
    }

    // Preview mode selector (2D UV / 3D Lit Sphere).
    let mode_row = kit::row(tree, "SurfacePreviewModeRow", 22.0, 4.0, [0.0; 2]);
    let is_lit = state.surface_preview.inspector_mode == InspectorPreviewMode::LitSphere;
    let uv_btn = kit::text_btn(tree, state, &control("ModeUv", path), None, "2D UV", false, 22.0, true, !is_lit, pk::TEXT);
    let lit_btn = kit::text_btn(tree, state, &control("ModeLit", path), None, "3D Lit Sphere", false, 22.0, true, is_lit, pk::TEXT);
    tree.add_child(mode_row, uv_btn);
    tree.add_child(mode_row, lit_btn);
    tree.add_child(content, mode_row);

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
}
