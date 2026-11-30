//! Fixed Editor Game captures for Once and the serialized missing-target case.
use super::*;

pub(super) fn verify(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    let scenes = project.join(PACK).join("scenes");
    open(editor, &scenes.join("Once.mscene.ron"))?;
    cmd(editor, "PlayButton");
    let owner = editor.entity("Animation");
    let panel = editor.entity("Panel");
    let sprite = editor.entity("Sprite");
    for frame in [60, 75] {
        while step_count(editor) < frame { cmd(editor, "StepButton"); }
        assert_eq!(editor.app.world.resource::<AnimationRuntime2D>().frame(owner).unwrap().tick, Some(60.0));
        assert_eq!(editor.app.world.get::<SpriteRenderer>(sprite).unwrap().sprite_slice_id, 23);
        assert_eq!(editor.app.world.get::<UiImage>(panel).unwrap().color, [0.0, 0.0, 1.0, 0.25]);
        assert_eq!(editor.app.world.get::<RectTransform>(panel).unwrap().anchored_position, [120.0, 60.0]);
        let image = capture_game(editor)?;
        pixel(&image, [100, 70], [255, 0, 255]);
        pixel(&image, [280, 30], [0, 0, 137]);
        image.save(output.join(format!("Once-f{frame}.png")))?;
    }
    cmd(editor, "StopButton");

    open(editor, &scenes.join("MissingTarget.mscene.ron"))?;
    cmd(editor, "PlayButton");
    for _ in 0..15 { cmd(editor, "StepButton"); }
    let panel = editor.entity("Panel");
    assert_eq!(editor.app.world.get::<UiImage>(panel).unwrap().color, [1.0; 4]);
    assert_eq!(editor.app.world.get::<RectTransform>(panel).unwrap().anchored_position, [0.0; 2]);
    let image = capture_game(editor)?;
    pixel(&image, [100, 70], [0, 255, 0]);
    pixel(&image, [160, 90], [255; 3]);
    image.save(output.join("MissingTarget-f15.png"))?;
    cmd(editor, "StopButton");
    println!("Editor Game: Once F60/F75 holds tick 60; MissingTarget F15 keeps author values");
    Ok(())
}
