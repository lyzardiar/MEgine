use super::{Verification, VerifyResult};
use me_ecs::{Mut, ParentEntity, SiblingIndex};
use me_platform::MouseButton::Left;
use me_scene::{SceneOp, TransactionBatch, TransactionLog};
use me_ui::UiRect;
use me_ui_bridge::{CanvasPrimitive, CanvasRuntime, PointerAction};
use std::path::Path;

const FLAG: &str = "--verify-canvas-sibling-order";
const POINT: [f32; 2] = [80.0, 80.0];
const SLOT: UiRect = UiRect { x: 0.0, y: 0.0, width: 320.0, height: 200.0 };

pub(super) fn dispatch(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == FLAG) else { return false; };
    let result = (|| -> VerifyResult {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("Canvas sibling order verification requires --nographics".into()); }
        let root = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("Canvas sibling order verification requires a fixture project")?;
        let root = std::path::absolute(root)?;
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new().name("canvas-sibling-order-verification".into()).stack_size(8 * 1024 * 1024);
            let job = worker.spawn_scoped(scope, || verify(&root).map_err(|error| error.to_string()))?;
            job.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            Ok(())
        })
    })();
    if let Err(error) = result {
        eprintln!("Canvas sibling order: {error}");
        std::process::exit(1);
    }
    true
}

fn verify(root: &Path) -> VerifyResult {
    let path = root.join("assets/Main.mscene.ron");
    let authored = blake3::hash(&std::fs::read(&path)?);
    let mut editor = Verification::with_dimensions(root, [320, 200])?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    let a = editor.entity("A");
    let root_entity = editor.entity("Root");
    editor.app.world.resource_scope(|world, mut log: Mut<TransactionLog>| -> VerifyResult {
        for (label, name) in [("before Play", "Edited Root"), ("redo after Stop", "Redo Root")] {
            log.apply(world, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetName { entity_bits: root_entity.to_bits(), name: name.into() }] })?;
        }
        log.undo(world)?;
        Ok(())
    })?;
    editor.state.scene_dirty = true;
    let history = labels(&editor);
    assert_eq!((history.0.len(), history.1.len()), (1, 1));

    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    assert!(me_script::call_canvas_action(&mut editor.app.world, a, "first", a, 0));
    assert_order(&mut editor, [1, 0, 2]);
    let a = editor.entity("A");
    let press = editor.state.route_game_pointer(&mut editor.app, SLOT, Some(POINT), PointerAction::Press(Left));
    assert_eq!(press.capture.map(|capture| capture.entity), Some(a));
    editor.state.exit_play_mode(&mut editor.app);
    assert!(!editor.state.is_playing && editor.state.scene_dirty);
    assert_order(&mut editor, [10, 30, 70]);
    assert_eq!(labels(&editor), history);
    assert_eq!(blake3::hash(&std::fs::read(&path)?), authored);

    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    let [a, b] = ["A", "B"].map(|name| editor.entity(name));
    assert!(me_script::call_canvas_action(&mut editor.app.world, a, "initial", b, 0));
    assert!(editor.app.world.non_send_mut::<me_script::ScriptHost>().drain_logs().is_empty());
    let release = editor.state.route_game_pointer(&mut editor.app, SLOT, Some(POINT), PointerAction::Release(Left));
    assert!(release.click.is_none());
    let world = &editor.app.world;
    let draw = world.resource::<CanvasRuntime>().draw_commands(world, |_, _, _| None);
    let top = draw.iter().rfind(|cmd| matches!(cmd.primitive, CanvasPrimitive::Solid { corner_radius: 0.0 }) && cmd.rect.contains(POINT[0], POINT[1]) && cmd.clip.contains(POINT[0], POINT[1]));
    assert_eq!(top.map(|cmd| cmd.color), Some([0.0, 0.0, 1.0, 1.0]));
    editor.state.route_game_pointer(&mut editor.app, SLOT, Some(POINT), PointerAction::Press(Left));
    let release = editor.state.route_game_pointer(&mut editor.app, SLOT, Some(POINT), PointerAction::Release(Left));
    assert_eq!(release.click.map(|click| click.button), Some(b));
    editor.state.exit_play_mode(&mut editor.app);
    println!("CSO-08 Editor: restored keys, parents, dirty state, Undo/Redo and scene BLAKE3 {authored}; re-entry Click B");
    Ok(())
}

fn assert_order(editor: &mut Verification, keys: [u32; 3]) {
    let parent = editor.entity("P");
    for (name, key) in ["A", "B", "C"].into_iter().zip(keys) {
        let entity = editor.entity(name);
        let world = &editor.app.world;
        assert_eq!(world.get::<SiblingIndex>(entity).map(|index| index.0), Some(key), "{name}");
        assert_eq!(world.get::<ParentEntity>(entity).map(|link| link.0), Some(parent), "{name}");
    }
}

fn labels(editor: &Verification) -> (Vec<(u64, String)>, Vec<(u64, String)>) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_labels(), log.redo_labels())
}
