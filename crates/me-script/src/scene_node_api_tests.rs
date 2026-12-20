use super::*;
use me_base::{ImageFillConfig, SpriteDrawMode};
use me_ecs::{SiblingIndex, SiblingOrdinal};

#[derive(Component)]
struct ImageRect([f32; 2]);
#[derive(Component)]
struct RectAngle(f32);
#[derive(Component)]
struct FixedRect(ScriptFixedRect);

struct NodeAdapter;

impl ScriptHostAdapter for NodeAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        TestAdapter.entity_name(world, entity)
    }

    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        if world.get::<ImageRect>(entity).is_some() { return None; }
        TestAdapter.get_text(world, entity)
    }

    fn get_image_fill(&self, world: &World, entity: Entity) -> Option<ScriptImageFillState> {
        world.get::<ImageRect>(entity)?;
        Some(ScriptImageFillState { draw_mode: SpriteDrawMode::Sliced, fill: ImageFillConfig::DEFAULT })
    }

    fn get_image_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        world.get::<ImageRect>(entity)?;
        Some(world.get::<TestScene>(entity)?.color)
    }

    fn get_text_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        self.get_text(world, entity)?;
        Some(world.get::<TestScene>(entity)?.color)
    }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        let color = match command {
            ScriptRuntimeCommand::ImageColor(color) if world.get::<ImageRect>(entity).is_some() => color,
            ScriptRuntimeCommand::TextColor(color) if self.get_text(world, entity).is_some() => color,
            _ => return,
        };
        if let Some(mut scene) = world.get_mut::<TestScene>(entity) { scene.color = color; }
    }

    fn get_anchored_position(&self, world: &World, entity: Entity) -> Option<[f32; 2]> {
        Some(world.get::<ImageRect>(entity)?.0)
    }

    fn get_fixed_rect(&self, world: &World, entity: Entity) -> Option<ScriptFixedRect> {
        Some(world.get::<FixedRect>(entity)?.0)
    }

    fn set_fixed_rect(&self, world: &mut World, entity: Entity, value: ScriptFixedRect) -> bool {
        let Some(mut rect) = world.get_mut::<FixedRect>(entity) else { return false; };
        if rect.0 == value { return false; }
        rect.0 = value;
        true
    }

    fn get_rect_rotation(&self, world: &World, entity: Entity) -> Option<f32> {
        Some(world.get::<RectAngle>(entity)?.0)
    }

    fn set_rect_rotation(&self, world: &mut World, entity: Entity, degrees: f32) -> bool {
        let Some(mut angle) = world.get_mut::<RectAngle>(entity) else { return false; };
        if angle.0 == degrees { return false; }
        angle.0 = degrees;
        true
    }

    fn set_anchored_position(&self, world: &mut World, entity: Entity, position: [f32; 2]) -> bool {
        let Some(mut rect) = world.get_mut::<ImageRect>(entity) else { return false; };
        if rect.0 == position { return false; }
        rect.0 = position;
        true
    }
}

#[test]
fn node_info_preserves_sibling_order_local_activity_and_entity_generations() {
    let project = Project::new();
    project.write("assets/tree.js", r#"
        let expired, removed;
        export default {
            onCanvasClick(ctx) {
                const root = ctx.getNodeInfo();
                if (expired) {
                    let rejected = false;
                    try { expired(); } catch (error) { rejected = error instanceof TypeError; }
                    if (!rejected || ctx.getNodeInfo(removed) !== null) throw Error("stale handle");
                    ctx.log.info("stale references rejected");
                    return;
                }
                if (root.name !== "Root" || root.parent !== null || root.children.length !== 3 ||
                    ctx.getNodeInfo(null) !== null) throw Error("root");
                const [a, b, c] = root.children;
                const first = ctx.getNodeInfo(a), second = ctx.getNodeInfo(b);
                if (first.name !== "item" || first.active || !first.hasImage || first.hasText ||
                    second.name !== "item" || !second.active || second.hasImage || !second.hasText ||
                    ctx.getNodeInfo(c).name !== "tail") throw Error("wrong order or component flags");
                if (first.parent.lo !== ctx.entity.lo || first.parent.hi !== ctx.entity.hi ||
                    ![root, root.children, a, first, first.parent].every(Object.isFrozen)) throw Error("references");
                const nested = first.children[0];
                if (!ctx.getNodeInfo(nested).active || ctx.isActive(nested)) throw Error("inherited active");
                expired = ctx.getNodeInfo;
                removed = c;
                ctx.log.info("tree");
            }
        };
    "#);
    let mut app = app();
    let root = app.world.spawn((TestScene::new("Root", 1), ScriptComponents::from_slots(vec![slot(1, "assets/tree.js")], 2))).id();
    let tail = app.world.spawn((TestScene::new("tail", 2), ParentEntity(root), SiblingIndex(7))).id();
    app.world.spawn((TestScene::new("item", 3), ParentEntity(root), SiblingIndex(1), SiblingOrdinal(9)));
    let first = app.world.spawn((TestScene::new("item", 4), ParentEntity(root), SiblingIndex(1), SiblingOrdinal(3),
        ImageRect([0.0; 2]), SceneActive(false))).id();
    app.world.spawn(ParentEntity(first));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(NodeAdapter)).unwrap();
    dispatch_canvas_click(&mut app.world, root, 1, None).unwrap();
    assert!(app.world.despawn(tail));
    app.world.spawn((TestScene::new("tail", 5), ParentEntity(root), SiblingIndex(7)));
    dispatch_canvas_click(&mut app.world, root, 1, None).unwrap();
    assert_eq!(trace(&mut app.world), ["tree", "stale references rejected"]);
}

#[test]
fn node_info_image_color_is_frozen_and_refreshes_after_script_overrides() {
    let project = Project::new();
    project.write("assets/fade.js", r#"
        export default {
            onUpdate(ctx) {
                const node = ctx.getNodeInfo();
                if (!node.hasImage || !Object.isFrozen(node.imageColor) ||
                    node.imageColor.join() !== "0.25,0.5,0.75,0.375") throw Error("authored tint");
                if (ctx.getNodeInfo(node.children[0]).imageColor !== null) throw Error("missing image");
                ctx.setImageColor(ctx.entity, [0.25, 0.5, 0.75, 0]);
                if (ctx.getNodeInfo().imageColor[3] !== 0.375) throw Error("uncommitted color");
            }
        };
    "#);
    project.write("assets/observe.js", r#"
        export default {
            onUpdate(ctx) {
                if (ctx.getNodeInfo(ctx.entity).imageColor.join() !== "0.25,0.5,0.75,0") throw Error("stale tint");
                ctx.log.info("transparent");
            }
        };
    "#);
    let mut app = app();
    let slots = vec![slot(1, "assets/fade.js"), slot(2, "assets/observe.js")];
    let scene = TestScene { color: [0.25, 0.5, 0.75, 0.375], ..TestScene::new("panel", 1) };
    let root = app.world.spawn((scene, ImageRect([0.0; 2]), ScriptComponents::from_slots(slots, 3))).id();
    app.world.spawn((TestScene::new("label", 2), ParentEntity(root)));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(NodeAdapter)).unwrap();
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["transparent"]);
    assert_eq!(app.world.get::<TestScene>(root).unwrap().color, [0.25, 0.5, 0.75, 0.0]);
}

#[test]
fn node_info_text_color_refreshes_after_commit_and_retains_color_on_rollback() {
    let project = Project::new();
    project.write("assets/tint.js", r#"
        export default {
            onUpdate(ctx) {
                const node = ctx.getNodeInfo();
                if (!node.hasText || !Object.isFrozen(node.textColor) ||
                    node.textColor.join() !== "0.25,0.5,0.75,0.375") throw Error("authored text tint");
                if (ctx.getNodeInfo(node.children[0]).textColor !== null) throw Error("image has text tint");
                ctx.setTextColor(ctx.entity, [1, 0.5, 0.25, 0]);
                if (ctx.getNodeInfo().textColor[3] !== 0.375) throw Error("uncommitted text tint");
            },
            onCanvasClick(ctx) {
                ctx.setTextColor(ctx.entity, [1, 1, 1, 1]);
                try { ctx.setTextColor(ctx.entity, [0, Infinity, 0, 1]); } catch (_) {}
            }
        };
    "#);
    project.write("assets/observe.js", r#"
        export default {
            onUpdate(ctx) {
                if (ctx.getNodeInfo().textColor.join() !== "1,0.5,0.25,0") throw Error("stale text tint");
                ctx.log.info("committed");
            }
        };
    "#);
    let mut app = app();
    let slots = vec![slot(1, "assets/tint.js"), slot(2, "assets/observe.js")];
    let scene = TestScene { color: [0.25, 0.5, 0.75, 0.375], ..TestScene::new("countdown", 1) };
    let root = app.world.spawn((scene, ScriptComponents::from_slots(slots, 3))).id();
    app.world.spawn((ImageRect([0.0; 2]), ParentEntity(root)));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(NodeAdapter)).unwrap();
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["committed"]);
    dispatch_canvas_click(&mut app.world, root, 1, None).unwrap();
    let errors = trace(&mut app.world);
    assert!(errors.iter().any(|message| message.contains("invalid host write in setTextColor")), "{errors:?}");
    assert_eq!(app.world.get::<TestScene>(root).unwrap().color, [1.0, 0.5, 0.25, 0.0]);
}

#[test]
fn fixed_rect_commits_between_slots_and_rolls_back_invalid_writes() {
    let project = Project::new();
    project.write("assets/writer.js", r#"
        export default {
            onUpdate(ctx) {
                const absent = ctx.getNodeInfo().children[0];
                const before = ctx.getFixedRect();
                if (before.join() !== "80,40,0.5,0.5" || !Object.isFrozen(before)) throw Error("authored rect");
                if (ctx.getFixedRect(absent) !== null) throw Error("unexpected child rect");
                ctx.setFixedRect(absent, [1, 1, 0, 0]);
                ctx.setFixedRect(ctx.entity, [120, 60, 1, 0]);
                if (ctx.getFixedRect().join() !== before.join()) throw Error("uncommitted rect");
            },
            onCanvasClick(ctx) {
                ctx.setFixedRect([0, 0, 0.25, 0.75]);
                try { ctx.setFixedRect([1, 1, 0, 1 + Number.EPSILON]); } catch (_) {}
            }
        };
    "#);
    project.write("assets/reader.js", r#"
        export default {
            onUpdate(ctx) {
                if (ctx.getFixedRect(ctx.entity).join() !== "120,60,1,0") throw Error("stale rect");
                ctx.log.info("committed");
            }
        };
    "#);
    let mut app = app();
    let slots = vec![slot(1, "assets/writer.js"), slot(2, "assets/reader.js")];
    let root = app.world.spawn((FixedRect(ScriptFixedRect::new([80.0, 40.0, 0.5, 0.5]).unwrap()),
        LocalTransform::IDENTITY, ScriptComponents::from_slots(slots, 3))).id();
    app.world.spawn(ParentEntity(root));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(NodeAdapter)).unwrap();
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["committed"]);
    dispatch_canvas_click(&mut app.world, root, 1, None).unwrap();
    let errors = trace(&mut app.world);
    assert!(errors.iter().any(|message| message.contains("invalid host write in setFixedRect")), "{errors:?}");
    assert_eq!(app.world.get::<FixedRect>(root).unwrap().0.components(), [120.0, 60.0, 1.0, 0.0]);
}

#[test]
fn rect_rotation_commits_between_slots_and_rolls_back_invalid_writes() {
    let project = Project::new();
    project.write("assets/writer.js", r#"
        export default {
            onUpdate(ctx) {
                const absent = ctx.getNodeInfo().children[0];
                if (ctx.getRectRotation() !== 15 || ctx.getRectRotation(absent) !== null) throw Error("authored rotation");
                ctx.setRectRotation(absent, 90);
                ctx.setRectRotation(ctx.entity, -450);
                if (ctx.getRectRotation() !== 15) throw Error("uncommitted rotation");
            },
            onCanvasClick(ctx) {
                ctx.setRectRotation(180);
                try { ctx.setRectRotation(1e300); } catch (_) {}
            }
        };
    "#);
    project.write("assets/reader.js", r#"
        export default {
            onUpdate(ctx) {
                if (ctx.getRectRotation(ctx.entity) !== -450) throw Error("stale rotation");
                ctx.log.info("committed");
            }
        };
    "#);
    let mut app = app();
    let slots = vec![slot(1, "assets/writer.js"), slot(2, "assets/reader.js")];
    let root = app.world.spawn((RectAngle(15.0), LocalTransform::IDENTITY, ScriptComponents::from_slots(slots, 3))).id();
    app.world.spawn(ParentEntity(root));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(NodeAdapter)).unwrap();
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["committed"]);
    dispatch_canvas_click(&mut app.world, root, 1, None).unwrap();
    let errors = trace(&mut app.world);
    assert!(errors.iter().any(|message| message.contains("invalid host write in setRectRotation")), "{errors:?}");
    assert_eq!(app.world.get::<RectAngle>(root).unwrap().0, -450.0);
    assert_eq!(*app.world.get::<LocalTransform>(root).unwrap(), LocalTransform::IDENTITY);
}

#[test]
fn anchored_position_is_staged_validated_and_refreshed_between_slots() {
    let project = Project::new();
    project.write("assets/writer.js", r#"
        export default {
            onUpdate(ctx) {
                ctx.setAnchoredPosition(ctx.entity, [7, -6]);
                const previous = ctx.getAnchoredPosition();
                if (!Object.isFrozen(previous) || previous[0] !== 3 || previous[1] !== 4 ||
                    ctx.getAnchoredPosition(ctx.getNodeInfo().children[0]) !== null) throw Error("read snapshot");
            },
            onCanvasClick(ctx) {
                ctx.setAnchoredPosition([10, 11]);
                try { ctx.setAnchoredPosition([0, Infinity]); } catch (_) {}
            }
        };
    "#);
    project.write("assets/reader.js", r#"
        export default {
            onUpdate(ctx) {
                const [x, y] = ctx.getAnchoredPosition(ctx.entity);
                if (x !== 7 || y !== -6) throw Error("stale position");
                ctx.log.info("committed");
            }
        };
    "#);
    let mut app = app();
    let slots = vec![slot(1, "assets/writer.js"), slot(2, "assets/reader.js")];
    let root = app.world.spawn((LocalTransform::IDENTITY, ImageRect([3.0, 4.0]), ScriptComponents::from_slots(slots, 3))).id();
    app.world.spawn(ParentEntity(root));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(NodeAdapter)).unwrap();
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["committed"]);
    dispatch_canvas_click(&mut app.world, root, 1, None).unwrap();
    let errors = trace(&mut app.world);
    assert!(errors.iter().any(|message| message.contains("invalid host write in setAnchoredPosition")), "{errors:?}");
    assert_eq!(app.world.get::<ImageRect>(root).unwrap().0, [7.0, -6.0]);
    assert_eq!(*app.world.get::<LocalTransform>(root).unwrap(), LocalTransform::IDENTITY);
}
