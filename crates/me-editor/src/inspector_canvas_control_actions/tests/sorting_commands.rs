use super::*;
use me_ecs::{
    LocalTransform,
    tilemap::{Grid2D, Tilemap},
};
use me_render::{LineRenderer2D, SpriteRenderer, SpriteShape2D, TrailRenderer2D};
use me_scene::TransactionLog;

#[test]
fn wave2_canvas_sorting_layer_menus_preserve_per_renderer_order_and_undo() {
    let mut editor = Editor::new();
    let grid = editor
        .app
        .world
        .spawn((
            SceneName("Grid".into()),
            LocalTransform::IDENTITY,
            Grid2D::default(),
        ))
        .id();
    let sprite = editor
        .app
        .world
        .spawn((
            SceneName("Sprite".into()),
            LocalTransform::IDENTITY,
            SpriteRenderer {
                order_in_layer: 17,
                ..Default::default()
            },
        ))
        .id();
    let tilemap = editor
        .app
        .world
        .spawn((
            SceneName("Tiles".into()),
            LocalTransform::IDENTITY,
            ParentEntity(grid),
            Tilemap::default(),
        ))
        .id();
    editor
        .app
        .world
        .get_mut::<Tilemap>(tilemap)
        .unwrap()
        .order_in_layer = 17;
    let line = editor
        .app
        .world
        .spawn((
            SceneName("Line".into()),
            LocalTransform::IDENTITY,
            LineRenderer2D {
                order_in_layer: 17,
                ..Default::default()
            },
        ))
        .id();
    let shape = editor
        .app
        .world
        .spawn((
            SceneName("Shape".into()),
            LocalTransform::IDENTITY,
            SpriteShape2D {
                order_in_layer: 17,
                ..Default::default()
            },
        ))
        .id();
    let trail = editor
        .app
        .world
        .spawn((
            SceneName("Trail".into()),
            LocalTransform::IDENTITY,
            TrailRenderer2D {
                order_in_layer: 17,
                ..Default::default()
            },
        ))
        .id();
    editor.app.tick_edit_only();

    type LayerAndOrder = fn(&App, Entity) -> (String, i32);
    let cases: [(Entity, &str, &str, LayerAndOrder); 5] = [
        (
            sprite,
            "SortingLayerPickBtn",
            "CanvasPick_SortingLayerPickBtn_",
            |app, entity| {
                let value = app.world.get::<SpriteRenderer>(entity).unwrap();
                (value.sorting_layer.clone(), value.order_in_layer)
            },
        ),
        (
            tilemap,
            "TilemapSortingLayerPickBtn",
            "CanvasPick_TilemapSortingLayerPickBtn_",
            |app, entity| {
                let value = app.world.get::<Tilemap>(entity).unwrap();
                (value.sorting_layer.clone(), value.order_in_layer)
            },
        ),
        (line, "Line2DLayer", "Line2DLayer_", |app, entity| {
            let value = app.world.get::<LineRenderer2D>(entity).unwrap();
            (value.sorting_layer.clone(), value.order_in_layer)
        }),
        (
            shape,
            "ShapeSortingLayerPickBtn",
            "ShapePick_",
            |app, entity| {
                let value = app.world.get::<SpriteShape2D>(entity).unwrap();
                (value.sorting_layer.clone(), value.order_in_layer)
            },
        ),
        (trail, "Trail2DLayer", "Trail2DLayer_", |app, entity| {
            let value = app.world.get::<TrailRenderer2D>(entity).unwrap();
            (value.sorting_layer.clone(), value.order_in_layer)
        }),
    ];
    let layers = [
        "Background",
        "Default",
        "Gameplay",
        "Foreground",
        "Overlay2D",
    ];
    let history = |editor: &Editor| editor.app.world.resource::<TransactionLog>().undo_len();
    for (owner, picker, row_prefix, read) in cases {
        editor.select(owner);
        assert_eq!(read(&editor.app, owner), ("Default".into(), 17));
        let before = history(&editor);
        for (index, layer) in layers.into_iter().enumerate() {
            editor.click(picker);
            editor.click(&format!("{row_prefix}{index}"));
            assert_eq!(read(&editor.app, owner), (layer.into(), 17), "{picker}");
            assert_eq!(history(&editor), before + index + 1, "{picker}");
        }
        for previous in ["Foreground", "Gameplay", "Default", "Background", "Default"] {
            assert!(editor.state.undo(&mut editor.app).is_some());
            assert_eq!(
                read(&editor.app, owner),
                (previous.into(), 17),
                "undo {picker}"
            );
        }
        assert_eq!(history(&editor), before);
    }
}
