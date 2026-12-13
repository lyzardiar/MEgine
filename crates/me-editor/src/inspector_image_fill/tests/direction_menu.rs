use super::*;
use crate::inspector_image_fill::gradient::{DIRECTION, MENU};
use me_scene::{UiImageGradientDirection as Direction, UiImageLinearGradient as Gradient};

#[test]
fn gradient_direction_menu_preserves_endpoints_and_rejects_a_changed_owner() {
    let mut fx = Fixture::new();
    let original = Gradient { start_color: [0.1, 0.2, 0.3, 1.0], end_color: [0.9, 0.8, 0.7, 0.6],
        reverse: true, direction: Direction::Horizontal };
    fx.app.world.get_mut::<UiImage>(fx.owner).unwrap().linear_gradient = Some(original);
    let other = fx.app.world.spawn((LocalTransform::IDENTITY, UiImage { linear_gradient: Some(original), ..Default::default() })).id();
    let before = fx.tx();
    for (command, direction) in [("UiImageGradientVertical", Direction::Vertical),
        ("UiImageGradientHorizontal", Direction::Horizontal)] {
        fx.command(DIRECTION);
        fx.command(command);
        assert_eq!(fx.image().linear_gradient, Some(Gradient { direction, ..original }));
    }
    assert_eq!(fx.tx(), before + 2);
    fx.state.undo(&mut fx.app).unwrap();
    assert_eq!(fx.image().linear_gradient, Some(Gradient { direction: Direction::Vertical, ..original }));
    for (anchor, action) in [(DIRECTION, "UiImageGradientVertical"), (MENU, "UiImageGradientReset")] {
        fx.state.select_entity(Some(fx.owner), &fx.app);
        fx.command(anchor);
        fx.state.select_entity(Some(other), &fx.app);
        fx.command(action);
        assert_eq!(fx.app.world.get::<UiImage>(other).unwrap().linear_gradient, Some(original));
        assert_eq!(fx.tx(), before + 1);
    }
}
