//! Deterministic wizard geometry and input checks, plus engine-backed template creation.

use super::{LaunchBaseline, check, fixture_executable, io, node, opened_at, ready, verify_error, wait};
use crate::{catalog::{Entry, Store}, input, install::{Install, scaffold_error}, shell::{self, Layout, rgb}, state::{Draft, Modal, State}, templates::{CARDS, TemplatePage}};
use me_project::{ENGINE_FILE, PROJECT_FILE, Project, ProjectError, ProjectTemplate, Result, Role, atomic_ron, same_directory};
use me_ui::{UiNode, UiRect, WidgetKind};
use std::{fs, path::{Path, PathBuf}, process::Command};
use winit::keyboard::{Key, ModifiersState as Mods, NamedKey as KeyName};

const WIDE: [u32; 2] = [1120, 720];
const NAME: &str = "已迁移 星海 2D 工程";
const NAME_INPUT: &str = "NewProjNameInput";
const ENGINE: &str = "NewProjEnginePickBtn";
const CREATE: &str = "NewProjCreateOnlyBtn";
const OPEN: &str = "NewProjCreateOpenBtn";
const CANCEL: &str = "HubModalCancel";
const PREVIEW: &str = "NewProjTargetPreview";
const SAMPLE: &str = "TemplateCard_CavernLantern";
const SUMMARY: [&str; 4] = [
    "Orthographic camera, 4 Sprites, Canvas HUD and script SDK",
    "320x180 pixel-perfect camera, 32 PPU Nearest sprites and Tiled stage",
    "Perspective camera, directional light, ground and HeroCube",
    "Clean startup scene with camera only and zero sample assets",
];
const BADGES: [(&str, u32); 6] = [("2D", 0x38bdf8), ("PX", 0x34d399), ("3D", 0xc792ea), ("EMP", 0x94a3b8), ("PRJ", 0xaaa8af), ("2D", 0x34d399)];

pub(crate) fn verify(root: &Path, install: &Install) -> Result<()> {
    let store = Store::new(root.join("template-state"));
    let alias = root.join("Template CLI Only");
    io(&alias, fs::create_dir(&alias))?;
    let mut manifest = install.manifest.clone();
    let executable = install.verify(Role::Cli)?;
    manifest.cli = PathBuf::from(executable.file_name().ok_or_else(|| verify_error("missing CLI executable name"))?);
    let _cli = fixture_executable(&executable, &alias.join(&manifest.cli))?;
    manifest.player = None;
    atomic_ron(&alias.join(ENGINE_FILE), &manifest, false)?;
    store.update(|catalog| { catalog.engines = vec![install.root.clone(), alias.clone()]; Ok(()) })?;
    let mut state = State::new(store, true);
    wait(&mut state, |s| s.snapshot.engines(Role::Cli).len() == 2, "template engines")?;
    let parent = layout_and_keyboard(&mut state, root)?;
    println!("HUB-T01–T04/T08/T09 layout and input passed");

    let original = parent.join("Default 3D");
    let mut command = Command::new(executable);
    crate::install::hide_console(&mut command);
    let output = io(&original, command.arg("new").arg(&original).output())?;
    check(output.status.success() && Project::open(&original)?.manifest.template == Some(ProjectTemplate::Basic3D), "HUB-T01 me-cli default must remain Basic 3D")?;

    create_projects(&mut state, &parent, install, &alias)?;
    println!("HUB-T05/T06 Hub metadata, T10 retry, T11 manifest and catalog compatibility passed");
    sample_project(&mut state, &parent, install, &alias)?;
    println!("HUB-T12 Cavern Lantern layout, keyboard, retry and project creation passed");
    println!("Desktop pending: system file dialog and IME, borderless resizing, cross-monitor DPI and windowed Editor/Player Ready");
    Ok(())
}

fn layout_and_keyboard(state: &mut State, root: &Path) -> Result<PathBuf> {
    let parent = (0..12).fold(root.to_owned(), |path, index| path.join(format!("超长的 中文工作目录 {index}")));
    io(&parent, fs::create_dir_all(&parent))?;
    let parent = io(&parent, parent.canonicalize())?;
    let empty = shell::build(state, WIDE, 1.0, None);
    check(label(&empty, "HubEmpty::description")? == "Choose a starter or playable sample, or add an existing project.", "HUB-T02 empty copy")?;
    input::key(state, &empty, &Key::Character("n".into()), Mods::CONTROL, None);
    check(draft(state)?.template == ProjectTemplate::Canvas2D && state.focus == NAME_INPUT, "HUB-T01 Ctrl+N default and focus")?;
    let initial = shell::build(state, WIDE, 1.0, None);
    let selected = node(&initial, "TemplateCard_2D")?;
    check(selected.style.fill_color == shell::SELECTED && selected.style.border_color == rgb(0x38bdf8), "HUB-T01 selected Canvas 2D visual")?;
    let outline = node(&initial, "NewProjNameInput::focusRing")?;
    let name_input = node(&initial, NAME_INPUT)?;
    check(name_input.style.border_color == rgb(0xf87171) && outline.style.border_width == 1.5 && outline.style.border_color == rgb(0xf472b6)
        && outline.computed_rect.width > name_input.computed_rect.width, "HUB-T04 empty name shows both validation and focus")?;
    hits(&initial, center(name_input.computed_rect), NAME_INPUT, "focused invalid name")?;

    state.ime.composing = true;
    state.ime.preedit = "星海".into();
    let preedit = shell::build(state, WIDE, 1.0, None);
    check(matches!(&node(&preedit, NAME_INPUT)?.kind, WidgetKind::TextInput { ime_preedit, .. } if ime_preedit == "星海"), "HUB-T04 IME preedit")?;
    for key in [KeyName::Tab, KeyName::Enter, KeyName::Space, KeyName::Escape] {
        press(state, WIDE, key, Mods::empty());
        check(state.focus == NAME_INPUT && draft(state)?.name.is_empty(), "HUB-T04 IME owns key")?;
    }
    state.ime = Default::default();
    type_text(state, "已迁移");
    press(state, WIDE, KeyName::Space, Mods::empty());
    type_text(state, "星海 2D 工程");
    check(draft(state)?.name == NAME && draft(state)?.folder == NAME, "HUB-T04 Unicode name and automatic folder")?;
    press(state, WIDE, KeyName::Tab, Mods::empty());
    check(state.focus == "NewProjParentInput", "HUB-T04 parent input follows name")?;
    let layout = shell::build(state, WIDE, 1.0, None);
    input::key(state, &layout, &Key::Character("a".into()), Mods::CONTROL, None);
    type_text(state, &parent.to_string_lossy());
    check(draft(state)?.parent_path().as_os_str() == parent.as_os_str() && !draft(state)?.manual_folder, "HUB-T08 raw parent path")?;
    let layout = shell::build(state, [640, 480], 1.0, None);
    let path = label(&layout, PREVIEW)?;
    check(path.starts_with("Target: ") && path.contains("...") && path.contains(NAME) && path.ends_with(PROJECT_FILE) && !path.contains(r"\\?\"), "HUB-T08 target elision")?;
    check(node(&layout, "NewProjParentInput")?.style.border_color == rgb(0xf472b6) && node(&layout, "NewProjParentInput")?.style.border_width == 1.5, "HUB-T04 focused input ring")?;
    let measure = |text: &str| crate::path_fmt::text_width(text, 11.0);
    let long_name = (1..60).map(|len| format!("{} 星海", "像素".repeat(len))).find(|name| {
        let width = 608.0 - 12.0 - 8.0;
        measure(&format!("Target: {name}")) <= width && measure(&format!("Target: {name}/{PROJECT_FILE}")) > width
    }).ok_or_else(|| verify_error("HUB-T08 two-line path fixture"))?;
    if let Some(Modal::New(form)) = &mut state.modal { form.folder.clone_from(&long_name); }
    let path = shell::build(state, [640, 480], 1.0, None);
    check(label(&path, PREVIEW)?.ends_with(&long_name) && label(&path, "NewProjTargetPreview::line_1")? == PROJECT_FILE, "HUB-T08 long folder and file retain both lines")?;
    if let Some(Modal::New(form)) = &mut state.modal { form.folder = NAME.into(); }

    for (logical, card, height, padding, gap) in [
        (WIDE, 52.0, 463.0, 12.0, 4.0), ([840, 600], 52.0, 463.0, 12.0, 4.0),
        ([680, 560], 44.0, 521.0, 10.0, 4.0), ([640, 480], 37.0, 451.0, 6.0, 3.0),
    ] {
        for dpi in [1.0, 1.5] {
            let physical = logical.map(|n| (n as f32 * dpi) as u32);
            geometry(state, logical, physical, dpi, [card, height, padding, gap], &parent)?;
        }
    }
    keyboard(state)?;
    Ok(parent)
}

fn geometry(state: &mut State, logical: [u32; 2], physical: [u32; 2], dpi: f32, [card_h, height, padding, gap]: [f32; 4], parent: &Path) -> Result<()> {
    let context = format!("physical {}x{}, logical {}x{}, DPI {}%", physical[0], physical[1], logical[0], logical[1], dpi * 100.0);
    let conflict = parent.join(NAME);
    io(&conflict, fs::create_dir(&conflict))?;
    let Some(Modal::New(form)) = &mut state.modal else { return Err(verify_error("wizard missing")); };
    form.engine_menu = true;
    let disabled = shell::build(state, physical, dpi, None);
    let pane = node(&disabled, "NewProjectModal")?;
    close(pane.computed_rect.height / dpi, height, &context)?;
    close(pane.computed_rect.width / dpi, (logical[0] as f32 - 32.0).clamp(320.0, 680.0), &context)?;
    close(pane.style.padding / dpi, padding, &context)?;
    close(pane.style.gap / dpi, gap, &context)?;
    check(label(&disabled, PREVIEW)?.contains("DestinationExists"), "HUB-T08 conflict code")?;
    check(label(&disabled, "NewProjTargetPreview::line_1")?.ends_with(NAME), "HUB-T08 conflict folder")?;
    check(node(&disabled, "NewProjFolderInput")?.style.border_color == rgb(0xf87171), "HUB-T08 red folder")?;
    visible(&disabled, "NewProjEngineChoices", physical, &context)?;
    for id in [CREATE, OPEN] {
        let area = visible(&disabled, id, physical, &context)?;
        check(!disabled.focus.iter().any(|focus| focus == id) && disabled.hit(center(area).0, center(area).1).is_none(), &format!("{id} enabled during preflight, {context}"))?;
    }
    check(io(&conflict, fs::read_dir(&conflict))?.next().is_none(), "HUB-T08 conflict changed directory")?;
    io(&conflict, fs::remove_dir(&conflict))?;

    state.modal_error = Some(ProjectError::new("UnsupportedTemplate", "The selected engine build does not support Pixel 2D.\nSelect a newer engine."));
    let enabled = shell::build(state, physical, dpi, None);
    close(node(&enabled, "NewProjectModal")?.computed_rect.height / dpi, height, &context)?;
    state.modal_error = None;
    let mut areas = Vec::new();
    for (index, id) in CARDS.iter().map(|card| card.id).enumerate() {
        let area = visible(&enabled, id, physical, &context)?;
        areas.push(area);
        close(area.height / dpi, card_h, &context)?;
        let badge_id = format!("{id}::badge");
        let badge = node(&enabled, &badge_id)?;
        close(badge.computed_rect.width / dpi, 34.0, &context)?;
        close(badge.computed_rect.height / dpi, 16.0, &context)?;
        check(label(&enabled, &badge_id)? == BADGES[index].0 && badge.style.border_color == rgb(BADGES[index].1), &format!("{id} badge, {context}"))?;
        check(label(&enabled, &format!("{id}::title"))? == ["Canvas 2D Starter", "Pixel 2D", "Basic 3D", "Empty"][index], &format!("{id} title, {context}"))?;
        let summary = format!("{id}::summary");
        check(label(&enabled, &summary)? == SUMMARY[index] && node(&enabled, &summary)?.style.ellipsis, &format!("{id} summary, {context}"))?;
        for child in [&badge_id, &summary] {
            hits(&enabled, center(node(&enabled, child)?.computed_rect), id, &context)?;
        }
    }
    for area in &areas[1..] { close(area.width, areas[0].width, &context)?; }
    if logical[0] >= 760 {
        close(areas[0].y, areas[1].y, &context)?;
        close(areas[2].y, areas[3].y, &context)?;
        close(areas[1].x, areas[3].x, &context)?;
        close(areas[0].x, areas[2].x, &context)?;
    } else {
        for area in &areas[1..] { close(area.x, areas[0].x, &context)?; }
    }
    check(areas[2].y >= areas[0].y + areas[0].height, &context)?;
    if logical[0] < 760 {
        check(areas.windows(2).all(|pair| pair[1].y >= pair[0].y + pair[0].height), &context)?;
    }
    for id in [CANCEL, CREATE, OPEN] {
        hits(&enabled, center(visible(&enabled, id, physical, &context)?), id, &context)?;
    }
    eprintln!("HUB-T03 {context}: disabled create geometry and enabled center hits passed");
    Ok(())
}

fn keyboard(state: &mut State) -> Result<()> {
    let layout = shell::build(state, WIDE, 1.0, None);
    check(layout.focus == [
        TemplatePage::Starters.id(), TemplatePage::Samples.id(), "TemplateCard_2D", "TemplateCard_Pixel2D", "TemplateCard_3D", "TemplateCard_Empty", NAME_INPUT,
        "NewProjParentInput", "NewProjBrowseBtn", "NewProjFolderInput", ENGINE, "NewProjEngineChoice_0", "NewProjEngineChoice_1", CANCEL, CREATE, OPEN,
    ], "HUB-T04 isolated focus order")?;
    state.set_focus(NAME_INPUT);
    press(state, WIDE, KeyName::Tab, Mods::SHIFT);
    check(state.focus == "TemplateCard_Empty", "HUB-T04 reverse Tab")?;
    press(state, WIDE, KeyName::ArrowUp, Mods::empty());
    check(state.focus == "TemplateCard_Pixel2D" && draft(state)?.template == ProjectTemplate::Pixel2D, "HUB-T04 grid Up")?;
    let layout = shell::build(state, WIDE, 1.0, None);
    let focused = node(&layout, "TemplateCard_Pixel2D")?;
    check(focused.style.border_color == rgb(0xf472b6) && focused.style.border_width == 1.5, "HUB-T04 focused card ring")?;
    state.modal_error = Some(scaffold_error(Some(2), "InvalidArgument: expected 2d or 3d, got \"pixel-2d\"", draft(state)?.parent_path(), ProjectTemplate::Pixel2D));
    let error = shell::build(state, WIDE, 1.0, None);
    check(label(&error, PREVIEW)?.contains("UnsupportedTemplate") && label(&error, "NewProjTargetPreview::line_1")?.contains("Select a newer engine"), "HUB-T09 retry instructions")?;
    press(state, WIDE, KeyName::ArrowLeft, Mods::empty());
    check(state.focus == "TemplateCard_2D" && draft(state)?.template == ProjectTemplate::Canvas2D && state.modal_error.is_none(), "HUB-T04 grid Left clears failure")?;
    press(state, WIDE, KeyName::ArrowDown, Mods::empty());
    check(state.focus == "TemplateCard_3D" && draft(state)?.template == ProjectTemplate::Basic3D, "HUB-T04 grid Down")?;
    press(state, WIDE, KeyName::ArrowRight, Mods::empty());
    check(state.focus == "TemplateCard_Empty" && draft(state)?.template == ProjectTemplate::Empty, "HUB-T04 grid Right")?;
    press(state, [640, 480], KeyName::ArrowDown, Mods::empty());
    check(state.focus == "TemplateCard_2D" && draft(state)?.template == ProjectTemplate::Canvas2D, "HUB-T04 narrow Down wrap")?;
    press(state, [640, 480], KeyName::ArrowUp, Mods::empty());
    check(state.focus == "TemplateCard_Empty" && draft(state)?.template == ProjectTemplate::Empty, "HUB-T04 narrow Up wrap")?;
    state.set_focus("TemplateCard_Pixel2D");
    press(state, WIDE, KeyName::Space, Mods::empty());
    check(draft(state)?.template == ProjectTemplate::Pixel2D, "HUB-T04 Space selects card")?;
    state.set_focus(ENGINE);
    press(state, WIDE, KeyName::Tab, Mods::empty());
    state.modal_error = Some(ProjectError::new("UnsupportedTemplate", "simulated older CLI"));
    press(state, WIDE, KeyName::Enter, Mods::empty());
    check(state.focus == ENGINE && !draft(state)?.engine_menu && state.modal_error.is_none(), "HUB-T04 engine choice clears failure")?;
    press(state, WIDE, KeyName::Space, Mods::empty());
    press(state, WIDE, KeyName::Escape, Mods::empty());
    check(state.focus == ENGINE && !draft(state)?.engine_menu, "HUB-T04 Escape closes dropdown first")?;
    press(state, WIDE, KeyName::Escape, Mods::empty());
    check(state.modal.is_none(), "HUB-T04 Escape cancels wizard")
}

fn create_projects(state: &mut State, parent: &Path, install: &Install, alias: &Path) -> Result<()> {
    let mut projects = Vec::new();
    for (index, name, engine, button) in [(1, "像素 星海工程", &install.root as &Path, CREATE), (3, "空白 星海工程", alias, OPEN)] {
        state.new_project();
        type_text(state, name);
        state.set_focus("NewProjParentInput");
        state.replace_text = true;
        type_text(state, &parent.to_string_lossy());
        state.set_focus(CARDS[index].id);
        press(state, WIDE, KeyName::Enter, Mods::empty());
        select_engine(state, engine)?;
        let target = parent.join(name);
        let layout = shell::build(state, WIDE, 1.0, None);
        check(layout.actionable(button), "HUB-T04 create button missing from focus ring")?;
        state.set_focus(button);
        press(state, WIDE, KeyName::Enter, Mods::empty());
        busy(state)?;
        wait(state, |s| s.modal.is_none() || s.modal_error.is_some(), "template creation")?;
        state.modal_error.clone().map_or(Ok(()), Err)?;
        let project = Project::open(&target)?;
        let root = &project.root;
        wait(state, |s| s.selected_row().is_some_and(|row| row.entry.root == *root), "new template project in recents")?;
        check(opened_at(&state.store, root)?.is_none(), "create updated opened timestamp before Ready")?;
        row(state, index, ["", "Pixel 2D", "", "Empty"][index])?;
        if button == OPEN {
            check(project.manifest.script_entry.is_empty() && project.script_warning().is_none(), "HUB-T06 blank script entry")?;
            let layout = shell::build(state, WIDE, 1.0, None);
            check(node(&layout, "HubScriptMissing").is_err(), "HUB-T06 spurious script warning")?;
            wait(state, |s| s.diagnostics.get(root).is_some_and(|error| error.error.code == "EngineUnavailable"), "HUB-T10 editor unavailable after create")?;
            let layout = shell::build(state, WIDE, 1.0, None);
            check(state.modal.is_none() && state.detail && label(&layout, "LaunchDiagnosticsCard::code")? == "EngineUnavailable", "HUB-T10 launch diagnostics")?;
            click(state, "HubProjEnginePickBtn")?;
            click(state, "HubProjectEngine_0")?;
            let baseline = LaunchBaseline::read(&state.store, root)?;
            click(state, "HubRetryLaunch")?;
            check(opened_at(&state.store, root)?.is_none(), "HUB-T10 timestamp changed before matching Ready")?;
            ready(state, install, root, Path::new(&project.manifest.startup_scene), Role::Editor, &baseline)?;
        }
        projects.push(project);
    }
    unknown_template(state, &projects[0])
}

fn sample_project(state: &mut State, parent: &Path, install: &Install, alias: &Path) -> Result<()> {
    let starters = TemplatePage::Starters.id();
    let samples = TemplatePage::Samples.id();
    let name = "萤石矿脉 Cavern Lantern";
    let folder = "萤石 独立样例";
    let template = ProjectTemplate::CavernLantern;
    state.new_project();
    type_text(state, name);
    state.set_focus("NewProjParentInput");
    state.replace_text = true;
    type_text(state, &parent.to_string_lossy());
    state.set_focus("NewProjFolderInput");
    state.replace_text = true;
    type_text(state, folder);

    click(state, "TemplateCard_Pixel2D")?;
    press(state, WIDE, KeyName::Tab, Mods::SHIFT);
    press(state, WIDE, KeyName::Tab, Mods::SHIFT);
    check(state.focus == samples && draft(state)?.template == ProjectTemplate::Pixel2D, "HUB-T12 Tab reaches tabs without changing the selection")?;
    press(state, WIDE, KeyName::Space, Mods::empty());
    check(state.focus == samples && draft(state)?.template == template, "HUB-T12 Space opens Samples and selects Cavern Lantern")?;
    press(state, WIDE, KeyName::ArrowLeft, Mods::empty());
    check(state.focus == starters && draft(state)?.template == ProjectTemplate::Pixel2D, "HUB-T12 starter selection restored")?;
    press(state, WIDE, KeyName::ArrowRight, Mods::empty());
    let samples_layout = shell::build(state, WIDE, 1.0, None);
    check(samples_layout.focus == [starters, samples, SAMPLE, NAME_INPUT, "NewProjParentInput", "NewProjBrowseBtn", "NewProjFolderInput", ENGINE, CANCEL, CREATE, OPEN],
        "HUB-T12 Samples focus order")?;
    press(state, WIDE, KeyName::Tab, Mods::empty());
    check(state.focus == SAMPLE, "HUB-T12 Tab reaches sample card")?;
    input::activate(state, "TemplateCard_Empty");
    check(state.focus == SAMPLE && draft(state)?.template == template, "HUB-T12 hidden starter cannot change the draft")?;
    for size in [WIDE, [640, 480]] {
        for key in [KeyName::ArrowUp, KeyName::ArrowDown, KeyName::ArrowLeft, KeyName::ArrowRight, KeyName::Space] {
            press(state, size, key, Mods::empty());
            check(state.focus == SAMPLE && draft(state)?.template == template, "HUB-T12 single-card keyboard navigation")?;
        }
    }

    select_engine(state, alias)?;
    state.modal_error = Some(scaffold_error(Some(2), r#"InvalidArgument: expected 2d, pixel-2d, 3d or empty, got "cavern-lantern""#, parent, template));
    press(state, WIDE, KeyName::Space, Mods::empty());
    for (logical, dpi) in [(WIDE, 1.0), ([640, 480], 1.0), ([640, 480], 1.5)] {
        let physical = logical.map(|length| (length as f32 * dpi) as u32);
        let layout = shell::build(state, physical, dpi, None);
        let context = "HUB-T12 sample with engine choices and retry message";
        for id in [starters, samples, SAMPLE, CANCEL, CREATE, OPEN] { hits(&layout, center(visible(&layout, id, physical, context)?), id, context)?; }
        let paint = me_ui::UiPainter::collect(&layout.tree);
        for id in [samples, OPEN] {
            let item = node(&layout, id)?;
            let UiRect { x, y, width, height } = item.computed_rect;
            check(paint.popup_sdf_rects.iter().any(|rect| rect.bounds == [x, y, width, height] && rect.fill_color == item.style.fill_color),
                &format!("HUB-T12 {id} paint differs from hit bounds at {dpi} DPI"))?;
        }
        for id in ["title", "goal", "keyboard", "gamepad"] {
            let id = format!("NewProjSampleGameplay::{id}");
            let area = visible(&layout, &id, physical, context)?;
            let item = node(&layout, &id)?;
            let WidgetKind::Label { text, font_size } = &item.kind else { return Err(verify_error("HUB-T12 missing gameplay text")); };
            check(crate::path_fmt::text_width(text, *font_size) + 2.0 * item.style.padding <= area.width, "HUB-T12 gameplay text fits")?;
        }
        check(node(&layout, "TemplateCard_2D").is_err() && node(&layout, samples)?.style.fill_color == shell::SELECTED
            && node(&layout, SAMPLE)?.style.fill_color == shell::SELECTED && label(&layout, "TemplateCard_CavernLantern::title")? == "Cavern Lantern"
            && label(&layout, "NewProjSampleGameplay::title")? == "Gameplay" && label(&layout, PREVIEW)?.contains("UnsupportedTemplate")
            && label(&layout, "NewProjTargetPreview::line_1")?.contains("Select a newer engine"), context)?;
    }
    press(state, WIDE, KeyName::Escape, Mods::empty());
    check(state.focus == ENGINE && !draft(state)?.engine_menu && state.modal_error.is_some(), "HUB-T12 Escape closes engine choices before wizard")?;
    select_engine(state, &install.root)?;
    let form = draft(state)?;
    check(form.template == template && form.name == name && form.folder == folder && form.manual_folder && same_directory(form.parent_path(), parent)
        && state.modal_error.is_none(), "HUB-T12 newer engine keeps sample draft and clears rejection")?;

    state.set_focus(CREATE);
    press(state, WIDE, KeyName::Enter, Mods::empty());
    busy(state)?;
    wait(state, |s| s.modal.is_none() || s.modal_error.is_some(), "sample creation")?;
    state.modal_error.clone().map_or(Ok(()), Err)?;
    let project = Project::open(&parent.join(folder))?;
    let manifest = &project.manifest;
    let path = "assets/canvas-platformer-sample";
    check(manifest.template == Some(template) && manifest.name == name && manifest.engine_build.as_ref() == Some(&install.manifest.build_id)
        && manifest.startup_scene == format!("{path}/scenes/Main.mscene.ron") && manifest.script_entry.is_empty() && project.script_warning().is_none(), "HUB-T12 created sample manifest")?;
    check(manifest.scenes.as_ref().is_some_and(|scenes| scenes.iter().any(|item| !item.enabled && item.path.ends_with("/BenchmarkRun.mscene.ron"))), "HUB-T12 benchmark scene is disabled")?;
    for asset in ["scenes/Main.mscene.ron", "Scripts/StageManager.js", "Textures/HeroSheet.png"] {
        check(project.root.join(path).join(asset).is_file() && project.root.join(path).join(format!("{asset}.meta")).is_file(), "HUB-T12 created sample contains assets and sidecars")?;
    }
    wait(state, |s| s.selected_row().is_some_and(|row| row.entry.root == project.root), "sample in recents")?;
    check(opened_at(&state.store, &project.root)?.is_none(), "HUB-T12 Create Only did not launch the sample")?;
    row(state, 5, "Cavern Lantern")
}

fn select_engine(state: &mut State, root: &Path) -> Result<()> {
    let index = state.snapshot.engines(Role::Cli).iter().position(|engine| same_directory(root, &engine.root)).ok_or_else(|| verify_error("missing template CLI engine"))?;
    state.set_focus(ENGINE);
    press(state, WIDE, KeyName::Space, Mods::empty());
    for _ in 0..=index { press(state, WIDE, KeyName::Tab, Mods::empty()); }
    check(state.focus == format!("NewProjEngineChoice_{index}"), "HUB-T04 keyboard engine choice")?;
    press(state, WIDE, KeyName::Enter, Mods::empty());
    Ok(())
}

pub(crate) fn busy(state: &mut State) -> Result<()> {
    let layout = shell::build(state, [640, 480], 1.0, None);
    check(draft(state)?.busy && layout.focus.is_empty() && label(&layout, PREVIEW)? == "Creating project via me-cli…", "HUB-T09 busy progress or enabled controls")?;
    for key in [KeyName::Tab, KeyName::ArrowDown, KeyName::Enter, KeyName::Escape] { press(state, WIDE, key, Mods::empty()); }
    input::activate(state, CANCEL);
    check(draft(state)?.busy && state.modal_error.is_none(), "HUB-T09 busy ignores controls")
}

fn row(state: &State, index: usize, detail: &str) -> Result<()> {
    let row = state.selected_row().ok_or_else(|| verify_error("selected template row missing"))?;
    let index_in_list = state.visible_rows().position(|(_, item)| item.entry.root == row.entry.root).ok_or_else(|| verify_error("selected template row filtered"))?;
    let id = format!("ProjRow_{index_in_list}::template");
    for dpi in [1.0, 1.5] {
        let layout = shell::build(state, WIDE.map(|value| (value as f32 * dpi) as u32), dpi, None);
        let badge = node(&layout, &id)?;
        check(label(&layout, &id)? == BADGES[index].0 && badge.style.text_color == rgb(BADGES[index].1)
            && badge.style.padding / dpi == 2.0 && badge.style.flex_shrink == 0.0 && !badge.style.ellipsis, &format!("{id} appearance at {dpi} DPI"))?;
        close(badge.computed_rect.width / dpi, 36.0, &id)?;
        check(crate::path_fmt::text_width(BADGES[index].0, 11.0 * dpi) + badge.style.padding * 2.0 <= badge.computed_rect.width, "badge text exceeds its slot")?;
        check(label(&layout, "HubDetails::2")? == format!("Schema v1 · {detail}"), "template detail copy")?;
    }
    Ok(())
}

fn unknown_template(state: &mut State, project: &Project) -> Result<()> {
    let path = project.root.join(PROJECT_FILE);
    let bytes = io(&path, fs::read_to_string(&path))?;
    let unknown = bytes.replace("Some(Pixel2D)", "Some(FutureVr)");
    check(unknown != bytes, "HUB-T11 fixture template field missing")?;
    io(&path, fs::write(&path, &unknown))?;
    let source = ron::to_string(&Entry::from_project(project)).map_err(|error| verify_error(error.to_string()))?;
    let parsed = ron::from_str::<Entry>(&source.replace("Some(Pixel2D)", "Some(FutureVr)")).map_err(|error| verify_error(error.to_string()))?;
    check(parsed.template.is_none() && parsed.root == project.root, "HUB-T11 catalog template did not degrade")?;
    state.select(project.root.clone());
    state.refresh();
    wait(state, |s| s.selected_row().is_some_and(|row| row.project.as_ref().is_ok_and(|project| project.manifest.template.is_none())), "HUB-T11 unknown manifest")?;
    let layout = shell::build(state, WIDE, 1.0, None);
    check(label(&layout, "HubDetails::1")? == "Available", "HUB-T11 unknown template unavailable")?;
    row(state, 4, "Existing project")?;
    check(io(&path, fs::read_to_string(&path))? == unknown, "HUB-T11 Hub rewrote unknown manifest")
}

fn click(state: &mut State, id: &str) -> Result<()> {
    let layout = shell::build(state, WIDE, 1.0, None);
    hits(&layout, center(node(&layout, id)?.computed_rect), id, "mouse route")?;
    input::activate(state, id);
    Ok(())
}

fn visible(layout: &Layout, id: &str, size: [u32; 2], context: &str) -> Result<UiRect> {
    let rect = node(layout, id)?.computed_rect;
    check(rect.x >= 0.0 && rect.y >= 0.0 && rect.width > 0.0 && rect.height > 0.0 && rect.x + rect.width <= size[0] as f32 + 0.5
        && rect.y + rect.height <= size[1] as f32 + 0.5, &format!("{id} outside viewport, {context}"))?;
    Ok(rect)
}

fn center(rect: UiRect) -> (f32, f32) { (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0) }

fn hits(layout: &Layout, (x, y): (f32, f32), id: &str, context: &str) -> Result<()> {
    let actual = layout.hit(x, y);
    check(actual.as_deref() == Some(id), &format!("{id} center hit {actual:?}, {context}"))
}

fn close(actual: f32, expected: f32, context: &str) -> Result<()> {
    // The layout engine rounds coordinates to physical pixels.
    check((actual - expected).abs() <= 1.0, &format!("expected {expected}, got {actual}, {context}"))
}

fn label<'a>(layout: &'a Layout, id: &str) -> Result<&'a str> {
    let UiNode { kind: WidgetKind::Label { text, .. }, .. } = node(layout, id)? else { return Err(verify_error(format!("{id} is not a label"))); };
    Ok(text)
}

fn type_text(state: &mut State, value: &str) {
    let layout = shell::build(state, WIDE, 1.0, None);
    input::key(state, &layout, &Key::Character(value.into()), Mods::empty(), Some(value));
}

fn press(state: &mut State, size: [u32; 2], key: KeyName, mods: Mods) {
    let layout = shell::build(state, size, 1.0, None);
    input::key(state, &layout, &Key::Named(key), mods, None);
}

fn draft(state: &State) -> Result<&Draft> {
    if let Some(Modal::New(draft)) = &state.modal { Ok(draft) } else { Err(verify_error("new project draft missing")) }
}
