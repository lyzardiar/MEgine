use super::*;

pub(crate) fn asset(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> Option<UiNodeId> {
    if !assets::library_path(path) && !assets::skeleton_path(path) { return None; }
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let width = (w - 14.0).max(1.0);
    let frame = column(tree, body, "InspectorContent", width, 4.0);
    let style = tree.get(frame).unwrap().style;
    tree.set_style(frame, UiStyle { absolute_pos: Some([7.0, 5.0 - state.insp_scroll]), ..style });
    let catalog = &state.skin2d.swap.assets;
    wrapped(tree, frame, "SkinSwap::AssetTitle", &assets::display_name(path), pk::HI, width);
    let library = catalog.libraries.values().find(|asset| asset.path == path);
    if let Some(library) = library {
        if let Some(error) = library.error() { wrapped(tree, frame, "SkinSwap::AssetError", error, pk::ERR, width); }
        if let Ok(data) = &library.asset {
            for cat in &data.categories {
                wrapped(tree, frame, &format!("SkinSwap::AssetCategory{}", cat.id), &format!("{} #{}", cat.name, cat.id), pk::HI, width);
                for part in &cat.parts {
                    let id = format!("SkinSwap::AssetPart{}_{}", cat.id, part.id);
                    wrapped(tree, frame, &id, &format!("{} #{}", part.name, part.id), pk::TEXT, width);
                    if let Some(error) = library.part_error(cat.id, part.id) {
                        wrapped(tree, frame, &format!("{id}::Problem"), &format!("Unavailable · {error}"), pk::ERR, width);
                    }
                }
            }
        }
    } else if let Some(skeleton) = catalog.skeletons.get(path) {
        match skeleton {
            Ok(skeleton) => for joint in &skeleton.skeleton.joints {
                wrapped(tree, frame, &format!("SkinSwap::AssetJoint{}", joint.id), &format!("{} #{}", joint.name, joint.id), pk::TEXT, width);
            },
            Err(error) => wrapped(tree, frame, "SkinSwap::AssetError", error, pk::ERR, width),
        }
    } else {
        wrapped(tree, frame, "SkinSwap::AssetError", "Shared Sprite asset sidecar is missing or invalid", pk::ERR, width);
    }
    Some(body)
}

fn hint(id: u32) -> String { format!("#{id}") }

fn part_name(library: Option<&SpritePartCategory2D>, id: u32) -> String {
    library.and_then(|cat| cat.part(id)).map_or_else(|| hint(id), |part| format!("{} #{}", part.name, part.id))
}

fn field(tree: &mut UiTree, state: &EditorState, frame: UiNodeId, id: &str, title: &str, value: &str, editable: bool, width: f32) {
    field_with_links(tree, state, frame, id, title, value, editable, width, &[]);
}

fn field_with_links(tree: &mut UiTree, state: &EditorState, frame: UiNodeId, id: &str, title: &str, value: &str, editable: bool, width: f32, links: &[(&str, &str, f32)]) {
    let label_id = format!("{id}::caption");
    let value_id = format!("{id}::value");
    let compact = width < 224.0;
    let caption = if compact { width } else { 86.0 };
    let links_width: f32 = links.iter().map(|link| link.2 + 4.0).sum();
    let inline = width - caption - links_width - 4.0 >= 76.0;
    let body = if compact { frame } else {
        let body = tree.spawn(format!("{id}::row"), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, width: Some(width), gap: 4.0, ..Default::default() });
        tree.add_child(frame, body);
        body
    };
    label(tree, body, &label_id, title, pk::MUTED, caption);
    let value_width = if compact { width } else { width - caption - 4.0 - if inline { links_width } else { 0.0 } };
    if editable {
        let focused = state.focus_panel == FocusPanel::Inspector && state.canvas_controls.focus.as_deref() == Some(id);
        let node = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: state.hovered == id, pressed: false }, UiStyle {
            width: Some(value_width), flex_shrink: 0.0, direction: FlexDir::Column, pad: Some([6.0, 5.0, 6.0, 5.0]),
            fill_color: if state.hovered == id { pk::HOVER } else { pk::INPUT }, border_width: 1.0,
            border_color: if focused { pk::HI } else { pk::INPUT_BORDER }, corner_radius: 3.0, ..Default::default()
        });
        tree.add_child(body, node);
        wrapped(tree, node, &value_id, &format!("{value} ▾"), pk::TEXT, value_width - 12.0);
    } else {
        let node = if compact { body } else { column(tree, body, &format!("{value_id}::wrap"), value_width, 0.0) };
        wrapped(tree, node, &value_id, value, pk::TEXT, value_width);
    }
    if !links.is_empty() {
        let nav = if inline { body } else if links.len() == 1 { frame } else { row(tree, frame, &format!("{id}::links"), width) };
        for &(id, text, span) in links {
            let span = if inline { span } else { (width + 4.0) / links.len() as f32 - 4.0 };
            action(tree, state, nav, id, text, pk::INFO, span);
        }
    }
}

pub(crate) fn root(tree: &mut UiTree, state: &EditorState, app: &App, parent: UiNodeId, entity: Entity, width: f32) {
    let binding = app.world.get::<SharedSpriteSkeleton2D>(entity);
    if binding.is_none() && (state.is_playing || state.skin2d.swap.add_root != Some(entity)) { return; }
    let folded = state.canvas_fields_folded.contains(FOLD);
    crate::insp_widgets::component_header(tree, state, parent, FOLD, Some((me_ui::icons::lucide::IMAGE, pk::IC_CANVAS)), "Shared Sprite Skeleton", !folded, None);
    if folded { return; }
    let frame = column(tree, parent, "SkinSwapRootCard", width, 3.0);
    tree.set_style(frame, UiStyle { pad: Some([8.0, 2.0, 8.0, 4.0]), ..tree.get(frame).unwrap().style });
    let width = (width - 16.0).max(1.0);
    let reference = binding.filter(|binding| binding.library_guid != AssetGuid::ZERO || !binding.library_path.is_empty());
    let library = reference.and_then(|_| group_library(state, app, entity));
    let value = library.map(|data| assets::display_name(&data.path));
    let fallback = if reference.is_some() { "Unresolved" } else { "Unassigned" };
    let library_links = [(LOCATE, "Locate", 46.0), (INSPECT, "Inspect Library", 88.0)];
    let links = if library.is_some() { library_links.as_slice() } else { &[] };
    field_with_links(tree, state, frame, LIBRARY, "Library", value.as_deref().unwrap_or(fallback), !state.is_playing, width, links);
    let Some(library) = library else {
        if let Some(reference) = reference {
            let detail = if reference.library_guid == AssetGuid::ZERO { "Library path could not be resolved".into() }
                else { format!("Library GUID could not be resolved · {}", reference.library_guid) };
            wrapped(tree, frame, "SkinSwap::MissingLibrary", &detail, pk::ERR, width);
            if !reference.library_path.is_empty() { wrapped(tree, frame, "SkinSwap::MissingLibraryPath", &reference.library_path, pk::ERR, width); }
        }
        return;
    };
    let skeleton = library.skeleton_path.as_deref().map(assets::display_name);
    let skeleton_links = [(SKELETON, "Inspect Skeleton", 98.0)];
    let links = if skeleton.is_some() { skeleton_links.as_slice() } else { &[] };
    field_with_links(tree, state, frame, "SkinSwapSkeleton", "Skeleton", skeleton.as_deref().unwrap_or("Unresolved"), false, width, links);
    if let Some(error) = library.error() { wrapped(tree, frame, "SkinSwap::LibraryProblem", error, pk::ERR, width); }
    let Ok(data) = &library.asset else { return; };
    label(tree, frame, "SkinSwap::Members", "Members", pk::HI, width);
    for cat in &data.categories {
        let id = format!("SkinSwap::Category{}", cat.id);
        wrapped(tree, frame, &id, &format!("{} #{}", cat.name, cat.id), pk::HI, width);
        let members: Vec<_> = occupants(app, entity, cat.id).collect();
        if members.is_empty() { wrapped(tree, frame, &format!("{id}::Unassigned"), "Unassigned", pk::MUTED, width); }
        for member in members {
            let Some(binding) = author_member(app, member) else { continue; };
            let member_id = format!("{id}::{}", member.to_bits());
            let select_id = format!("{SELECT_MEMBER}{}", member.to_bits());
            let select_label = format!("Select {}", name(app, member));
            if width >= 288.0 {
                let row = tree.spawn(format!("{member_id}::row"), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, width: Some(width), gap: 4.0, ..Default::default() });
                tree.add_child(frame, row);
                let nav_width = 106.0;
                action(tree, state, row, &select_id, &select_label, pk::TEXT, nav_width);
                let summary = column(tree, row, &format!("{member_id}::status"), width - nav_width - 4.0, 1.0);
                status(tree, state, app, summary, member, binding, Some(library), Some(cat), &member_id, width - nav_width - 4.0, true);
            } else {
                status(tree, state, app, frame, member, binding, Some(library), Some(cat), &member_id, width, true);
                action(tree, state, frame, &select_id, &select_label, pk::TEXT, width);
            }
        }
    }
}

pub(crate) fn mode(tree: &mut UiTree, state: &EditorState, app: &App, frame: UiNodeId, entity: Entity, width: f32) -> bool {
    let shared = is_shared(state, app, entity);
    let value = match (shared, state.is_playing) {
        (true, false) => "Shared",
        (false, false) => "Independent Rig",
        (true, true) => "Shared · read-only",
        (false, true) => "Independent Rig · read-only",
    };
    field(tree, state, frame, MODE, "Binding Mode", value, !state.is_playing, width);
    shared
}

pub(crate) fn member(tree: &mut UiTree, state: &EditorState, app: &App, frame: UiNodeId, entity: Entity, width: f32) {
    let context = draft(state, app, entity);
    let stored = author_member(app, entity);
    let showing_draft = state.skin2d.swap.draft.is_some_and(|draft| draft.entity == entity);
    let root_name = context.root.map(|root| format!("{} #{}", name(app, root), stable_id(app, root)))
        .or_else(|| stored.map(|member| format!("#{}", member.group_root_id)));
    let select_root = "Select Root";
    let root_links = [(SELECT_ROOT, select_root, kit::measure(select_root, 12.0, FontKind::Sans) + 18.0)];
    let links = if context.root.is_some() { root_links.as_slice() } else { &[] };
    field_with_links(tree, state, frame, ROOT, "Group Root", root_name.as_deref().unwrap_or("Unassigned"), !state.is_playing, width, links);
    let library = context.root.and_then(|root| group_library(state, app, root));
    let cat = context.category.and_then(|id| library?.asset.as_ref().ok()?.category(id));
    let category_name = cat.map(|cat| format!("{} #{}", cat.name, cat.id)).or_else(|| context.category.map(hint));
    field(tree, state, frame, CATEGORY, "Category", category_name.as_deref().unwrap_or("Unassigned"), !choices(state, app, CATEGORY, entity).is_empty(), width);
    let author = stored.filter(|member| !showing_draft || context.root.is_some_and(|root| stable_id(app, root) == member.group_root_id) && context.category == Some(member.category_id));
    let part = author.map(|member| {
        let part = part_name(cat, member.part_id);
        if state.is_playing { format!("{part} · read-only") } else { part }
    });
    field(tree, state, frame, AUTHOR, "Author Part", part.as_deref().unwrap_or("Unassigned"), !choices(state, app, AUTHOR, entity).is_empty(), width);
    if let Some(binding) = author { status(tree, state, app, frame, entity, binding, library, cat, "SkinSwap::Member", width, false); }
    else if library.is_some() { action(tree, state, frame, INSPECT_MEMBER_LIBRARY, "Inspect Library", pk::INFO, width); }
    if let Some(error) = renderer_fault(app, entity) {
        wrapped(tree, frame, "SkinSwap::RendererProblem", error, pk::ERR, width);
        if !state.is_playing {
            let (id, text) = if app.world.get::<SpriteRenderer>(entity).is_some() { ("Btn_Skin2dSetSimpleMode", "Switch Draw Mode to Simple") }
                else { ("Btn_Skin2dAddSpriteRenderer", "+ Add SpriteRenderer") };
            action(tree, state, frame, id, text, pk::INFO, width);
        }
    }
}

fn fault(app: &App, entity: Entity, binding: SpritePartMember2D, library: Option<&assets::Library>, cat: Option<&SpritePartCategory2D>) -> Option<String> {
    let Some(root) = group_root(app, binding.group_root_id) else { return Some(format!("Missing group root #{}", binding.group_root_id)); };
    if !parents(app, entity).any(|p| p == root) { return Some("Member must be a descendant of its group root".into()); }
    if let Some(other) = occupants(app, root, binding.category_id).find(|&other| other != entity) { return Some(format!("Category already occupied by {}", name(app, other))); }
    if let Some(error) = renderer_fault(app, entity) { return Some(error.into()); }
    if app.world.get::<SpriteSkin2D>(entity).is_some_and(|skin| skin.rig_guid.is_some() || !skin.rig_path.is_empty()) { return Some("Independent Rig and Shared bindings are both set".into()); }
    let Some(library) = library else { return Some("Part library could not be resolved".into()); };
    if let Some(error) = library.part_error(binding.category_id, binding.part_id) { return Some(error.into()); }
    if cat.is_none() { return Some(format!("Category #{} is absent from the library", binding.category_id)); }
    if cat.and_then(|cat| cat.part(binding.part_id)).is_none() { return Some(format!("Part #{} is absent from category #{}", binding.part_id, binding.category_id)); }
    None
}

fn status(tree: &mut UiTree, state: &EditorState, app: &App, frame: UiNodeId, entity: Entity, binding: SpritePartMember2D, library: Option<&assets::Library>,
          cat: Option<&SpritePartCategory2D>, id: &str, width: f32, summary: bool) {
    let fault = fault(app, entity, binding, library, cat);
    let show_library = !summary && library.is_some() && (state.is_playing || fault.is_some());
    if let Some(error) = fault {
        let detail = if summary { format!("{} · {error}", part_name(cat, binding.part_id)) } else { error };
        wrapped(tree, frame, id, &format!("✖ Invalid Binding · {detail} · Fallback: static SpriteRenderer"), pk::ERR, width);
    } else if app.world.get::<SpriteSkin2D>(entity).is_some_and(|skin| !skin.enabled) {
        wrapped(tree, frame, id, "Disabled · Static SpriteRenderer", pk::MUTED, width);
    } else if !state.is_playing {
        if summary { wrapped(tree, frame, id, &format!("✓ Ready · {}", part_name(cat, binding.part_id)), pk::OK, width); }
        else if let Some((skeleton, part)) = library.and_then(|lib| lib.skeleton.as_ref().ok()).zip(cat.and_then(|cat| cat.part(binding.part_id))) {
            wrapped(tree, frame, id, &format!("✓ Ready · {} Joints · {} Vertices · {} Triangles", skeleton.skeleton.joints.len(), part.mesh.vertices.len(), part.mesh.indices.len() / 3), pk::OK, width);
        }
    }
    if show_library { action(tree, state, frame, INSPECT_MEMBER_LIBRARY, "Inspect Library", pk::INFO, width); }
    if state.is_playing {
        let category_name = cat.map_or_else(|| format!("category #{}", binding.category_id), |cat| format!("{} #{}", cat.name, cat.id));
        let report = super::runtime_report(state, app, binding, &category_name, |id| part_name(cat, id));
        let active = report.active.map_or_else(|| "Static SpriteRenderer".into(), |id| part_name(cat, id));
        wrapped(tree, frame, &format!("{id}::Active"), &format!("Active Part · {active}"), pk::TEXT, width);
        if !summary && !choices(state, app, REQUEST, entity).is_empty() {
            field(tree, state, frame, REQUEST, "Request Part", "Choose part", true, width);
        }
        if let Some(part) = report.queued {
            wrapped(tree, frame, &format!("{id}::Queued"), &format!("◷ Queued · {} · next fixed step", part_name(cat, part)), pk::WARN, width);
        }
        if let Some((text, error)) = report.result {
            wrapped(tree, frame, &format!("{id}::Result"), &text, if error { pk::ERR } else { pk::OK }, width);
        }
    }
}
