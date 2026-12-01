//! Missing Sprite inputs, saved references and first-capture recovery.

use super::{GAUGE, HALF, Verification, VerifyResult, capture, image, label, node, select};
use super::playback::{BG, pixel};
use crate::theme_ext::pk;
use me_asset::{AssetMeta, ImporterKind};
use me_scene::UiImage;
use std::{fs, path::{Path, PathBuf}};

const SLICE: &str = "P14_SliceBorder_Filled";

pub(super) fn missing(editor: &mut Verification, output: &Path) -> VerifyResult {
    let half = select(editor, HALF);
    let slice = editor.entity(SLICE);
    let original = [image(editor, half).clone(), image(editor, slice).clone()];
    let initial = capture(editor)?;
    let gauge = FileBackup::read(editor.state.project_root.join(GAUGE))?;
    fs::remove_file(&gauge.path)?;
    editor.state.refresh_assets();
    let source = capture(editor)?;
    missing_label(editor, "Missing (quad_gauge.png)");
    for (point, bright) in [([416, 48], true), ([432, 48], false), ([416, 64], false), ([432, 64], true)] {
        checker(&source, point, bright);
    }
    pixel(&source, [360, 48], BG);
    source.save(output.join("missing-source-editor.png"))?;
    save_preserved(editor, &output.join("missing-source-preserved.mscene.ron"), &original)?;
    gauge.restore()?;
    editor.state.refresh_assets();
    assert_eq!(capture(editor)?, initial, "CIFU-10 source recovery on next capture");

    let sidecar = FileBackup::read(AssetMeta::sidecar_path(&editor.state.project_root.join(GAUGE)))?;
    let mut meta = AssetMeta::read(&gauge.path, GAUGE, ImporterKind::Sprite)?;
    let slices = meta.sprite.slices.len();
    meta.sprite.slices.retain(|slice| slice.id != 2);
    assert_eq!(meta.sprite.slices.len() + 1, slices, "CIFU-10 missing slice mutation");
    meta.write(&gauge.path)?;
    editor.state.refresh_assets();
    select(editor, SLICE);
    let missing = capture(editor)?;
    missing_label(editor, "Missing Slice #2 (quad_gauge.png)");
    checker(&missing, [1048, 204], true);
    checker(&missing, [1064, 204], false);
    pixel(&missing, [1132, 204], BG);
    missing.save(output.join("missing-slice-editor.png"))?;
    save_preserved(editor, &output.join("missing-slice-preserved.mscene.ron"), &original)?;
    assert_eq!([image(editor, half).clone(), image(editor, slice).clone()], original, "CIFU-10 binding changed during faults");
    sidecar.restore()?;
    editor.state.refresh_assets();
    let recovered = capture(editor)?;
    assert_eq!(recovered, initial, "CIFU-10 slice recovery on next capture");
    recovered.save(output.join("recovered-editor.png"))?;
    assert_eq!([image(editor, half).clone(), image(editor, slice).clone()], original, "CIFU-10 recovered binding");
    println!("CIFU-10 PASS distinct red source/slice feedback and 8x8 checker probes, saved original GUID/path/slice/fill and full-frame recovery");
    Ok(())
}

fn missing_label(editor: &mut Verification, expected: &str) {
    let tree = editor.tree();
    assert_eq!(node(&tree, "UiImgSpritePickBtn").style.border_color, pk::ERR);
    assert_eq!(label(&tree, "UiImgSpritePickBtn::lbl"), expected);
}

fn checker(frame: &image::RgbaImage, [x, y]: [u32; 2], bright: bool) {
    let [r, g, b, a] = frame.get_pixel(x, y).0;
    assert!(r.saturating_sub(g) > 20 && b.saturating_sub(g) > 20 && a == 255,
        "CIFU-10 ({x},{y}) not checker: {:?}", [r, g, b, a]);
    assert!(if bright { r > 190 && b > 190 } else { r < 120 && b < 120 },
        "CIFU-10 ({x},{y}) wrong checker phase: {:?}", [r, g, b, a]);
}

struct FileBackup { path: PathBuf, bytes: Vec<u8> }

impl FileBackup {
    fn read(path: PathBuf) -> std::io::Result<Self> { Ok(Self { bytes: fs::read(&path)?, path }) }
    fn restore(&self) -> std::io::Result<()> { fs::write(&self.path, &self.bytes) }
}

impl Drop for FileBackup {
    fn drop(&mut self) {
        if fs::read(&self.path).as_deref().is_ok_and(|bytes| bytes == self.bytes) { return; }
        if let Err(err) = self.restore() { eprintln!("restore temporary fixture {:?}: {err}", self.path); }
    }
}

fn save_preserved(editor: &mut Verification, path: &Path, original: &[UiImage; 2]) -> VerifyResult {
    let dirty = editor.state.scene_dirty;
    let original_path = editor.state.active_scene_path.replace(path.to_path_buf());
    let original_name = editor.state.active_scene_name.clone();
    editor.state.save_current_scene(&mut editor.app);
    editor.state.active_scene_path = original_path;
    editor.state.active_scene_name = original_name;
    editor.state.scene_dirty = dirty;
    let saved = me_scene::load_scene_ron(path)?;
    for (name, expected) in [HALF, SLICE].into_iter().zip(original) {
        let actual = saved.entities.iter().find(|record| record.name == name).and_then(|record| record.ui_image.as_ref());
        assert_eq!(actual, Some(expected), "CIFU-10 save lost original Image reference/fill for {name}");
    }
    Ok(())
}
