use super::*;
use crate::controls_ctx::{find_named_rect, hover_name};

#[test]
fn game_toolbar_controls_fit_and_hit_across_compact_breakpoints() {
    let mut state = EditorState::default();
    state.tools.localization.preview_locale = Some("zh-Hant-TW-very-long-variant".into());
    for aspect in [crate::state::GameAspect::Free, crate::state::GameAspect::Fixed([1920, 1080])] {
        state.game_aspect = aspect;
        for pixel in [GamePixelStatus::Disabled, GamePixelStatus::NoCamera, GamePixelStatus::Unavailable("test")] {
            for hidden in [0, 1, 100] {
                for width in [200.0, 220.0, 239.0, 240.0, 249.0, 250.0, 359.0, 360.0, 379.0, 380.0,
                    439.0, 440.0, 442.0, 479.0, 480.0, 559.0, 560.0, 639.0, 640.0, 659.0, 660.0, 719.0, 720.0, 800.0, 900.0, 1000.0] {
                    let mut tree = UiTree::new();
                    let root = tree.spawn("ToolbarFixture", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(28.0), ..Default::default() });
                    let bar = build_game_toolbar(&mut tree, &state, pixel, width, hidden, false);
                    tree.add_child(root, bar);
                    tree.set_root(root);
                    tree.compute_layout(width, 28.0);
                    let locale = find_named_rect(&tree, "GameLocalePreviewBtn").unwrap();
                    if width >= 560.0 {
                        let group = find_named_rect(&tree, "GameLocalePreview").unwrap();
                        assert!(locale.width <= 140.0 && group.width == locale.width + 48.0, "{locale:?} {group:?}");
                    }
                    let mut previous = 0.0;
                    for id in &tree.get(bar).unwrap().children {
                        let node = tree.get(*id).unwrap();
                        let r = node.computed_rect;
                        assert!(r.x + 0.01 >= previous && r.x + r.width <= width + 0.01, "{width}px {pixel:?} hidden={hidden} {} {r:?}", node.name);
                        previous = r.x + r.width;
                    }
                    assert!(width - previous >= 5.99, "{width}px {pixel:?} hidden={hidden} edge={previous}");
                    for id in ["GameAspectBtn", "GameLocalePreviewBtn", "GameMaxOnPlayBtn", "GameMuteBtn", "GameStatsBtn", "GameGizmosBtn"]
                        .into_iter().chain((hidden > 0).then_some("GameCanvasDiagBtn"))
                        .chain((width >= 560.0).then_some(["GameLocalePrevBtn", "GameLocaleNextBtn"]).into_iter().flatten()) {
                        let r = find_named_rect(&tree, id).expect(id);
                        assert!(r.x >= 0.0 && r.x + r.width <= width && r.width >= 20.0, "{width}px {pixel:?} hidden={hidden} {id} {r:?}");
                        assert_eq!(hover_name(&tree, r.x + r.width / 2.0, r.y + r.height / 2.0), id, "{width}px {id}");
                    }
                }
            }
        }
    }
}
