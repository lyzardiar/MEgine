use super::*;
use me_scene::{animation_2d::AnimationRuntime2D, sprite_parts_2d::{SpritePartFault2D, SpritePartRuntime2D, SpritePartSlot2D}};

#[derive(Default)]
pub(super) struct Requests {
    records: HashMap<SpritePartSlot2D, Request>,
}

struct Request {
    pending: Option<u32>,
    first_step: u64,
    previous: Option<u32>,
    recent: Option<Outcome>,
}

#[derive(Clone)]
enum Outcome {
    Applied(u32, u64),
    AlreadyActive(u32),
    Rejected(u32, SpritePartFault2D),
}

#[derive(Default)]
pub(super) struct Report {
    pub active: Option<u32>,
    pub queued: Option<u32>,
    pub result: Option<(String, bool)>,
}

/// The Inspector and headless Editor replay share this entry point.
pub(crate) fn queue_request(state: &mut EditorState, app: &mut App, group_root_id: u64, category_id: u32, part_id: u32) -> bool {
    if !state.is_playing { return false; }
    observe(state, app);
    let slot = SpritePartSlot2D { group_root_id, category_id };
    let previous = app.world.get_resource::<SpritePartRuntime2D>().and_then(|runtime| runtime.status(slot)).and_then(|status| status.active_part_id);
    let first_step = step(app) + 1;
    if !SpritePartRuntime2D::enqueue(&mut app.world, group_root_id, category_id, part_id) { return false; }
    let entry = state.skin2d.swap.requests.records.entry(slot).or_insert(Request { pending: None, first_step, previous, recent: None });
    if entry.pending.is_none() { entry.first_step = first_step; entry.previous = previous; }
    entry.pending = Some(part_id);
    true
}

fn step(app: &App) -> u64 { app.world.get_resource::<AnimationRuntime2D>().map_or(0, AnimationRuntime2D::steps) }

pub(crate) fn observe(state: &mut EditorState, app: &App) {
    let Some(runtime) = app.world.get_resource::<SpritePartRuntime2D>() else { return; };
    let step = step(app);
    for (slot, entry) in &mut state.skin2d.swap.requests.records {
        if step < entry.first_step { continue; }
        let Some(latest) = entry.pending.take() else { continue; };
        let status = runtime.status(*slot);
        let active = status.as_ref().and_then(|status| status.active_part_id);
        let rejection = status.as_ref().and_then(|status| status.last_rejection.as_ref())
            .or_else(|| runtime.rejections().iter().rev().find(|r| r.request.slot == *slot));
        entry.recent = if let Some(rejection) = rejection.filter(|r| r.request.part_id == latest) {
            Some(Outcome::Rejected(latest, rejection.reason.clone()))
        } else if Some(latest) == entry.previous && active == entry.previous {
            Some(Outcome::AlreadyActive(latest))
        } else {
            active.filter(|part| Some(*part) != entry.previous).map(|part| Outcome::Applied(part, entry.first_step))
        };
    }
}

pub(super) fn runtime_report(state: &EditorState, app: &App, binding: SpritePartMember2D, category_name: &str, label: impl Fn(u32) -> String) -> Report {
    let slot = SpritePartSlot2D { group_root_id: binding.group_root_id, category_id: binding.category_id };
    let status = app.world.get_resource::<SpritePartRuntime2D>().and_then(|runtime| runtime.status(slot));
    let Some(status) = status else { return Report::default(); };
    let result = state.skin2d.swap.requests.records.get(&slot).and_then(|entry| entry.recent.as_ref()).map(|outcome| match outcome {
        Outcome::Applied(part, step) => (format!("✓ Applied · {} · F{step}", label(*part)), false),
        Outcome::AlreadyActive(part) => (format!("✓ Already active · {}", label(*part)), false),
        Outcome::Rejected(part, reason) => (format!("✖ Rejected · #{} · {}", part, describe(reason, category_name)), true),
    });
    let result = result.or_else(|| status.last_rejection.map(|rejection| {
        (format!("✖ Rejected · #{} · {}", rejection.request.part_id, describe(&rejection.reason, category_name)), true)
    }));
    Report { active: status.active_part_id, queued: status.pending_part_id, result }
}

fn describe(reason: &SpritePartFault2D, category: &str) -> String {
    use SpritePartFault2D::*;
    match reason {
        GroupMissing => "Group root could not be resolved".into(),
        OutsideGroup => "Member is outside its group root".into(),
        MixedBinding => "Independent Rig and Shared bindings are both set".into(),
        SpriteMissing => "SpriteRenderer is required".into(),
        DrawMode => "SpriteRenderer Draw Mode must be Simple".into(),
        DuplicateCategory => "Category is already occupied".into(),
        UnknownCategory => format!("Category {category} is absent from the library"),
        UnknownPart => format!("Part is not in {category}"),
        MemberMissing => "No enabled member in this category".into(),
        BoneAssetMismatch => "Skeleton GUID differs from library".into(),
        InvalidBindOrigin => "Part bind origin is not finite".into(),
        InvalidLibrary(error) | InvalidSkeleton(error) | InvalidMesh(error) | InvalidWeights(error) | MissingSlice(error) => error.clone(),
    }
}
