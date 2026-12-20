use super::*;
use me_script::{LoadedScriptModule, ScriptComponents, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader,
    begin_play_session, call_canvas_entity_click, call_canvas_global_callback};
use std::sync::Arc;

struct Source;

impl ScriptSourceLoader for Source {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
        let executable_js = if path == "assets/main.js" { r#"
            globalThis.invalidSprite = (lo, hi) => {
                const actor = {lo, hi};
                const ref = {spritePath:"assets/icons/ice.png", spriteGuid:"00112233-4455-6677-8899-aabbccddeeff"};
                ME.setImageSprite(actor, ref);
                ME.setImageColor(actor, [1, 0, 0, 1]);
                const reject = (value, kind) => {
                    try { ME.setImageSprite(actor, value); }
                    catch (err) { if (err instanceof kind) return; throw err; }
                    throw Error("unexpectedly accepted " + JSON.stringify(value));
                };
                for (const spritePath of ["../a.png", "assets/../a.png", "assets/./a.png", "assets//a.png",
                    "assets/.cache/a.png", "assets/drive:c.png", "assets/dir\\file.png", "assets/data.js",
                    "/assets/a.png", "assets/a\u0000.png", null]) reject({...ref, spritePath}, TypeError);
                for (const spriteGuid of ["", "bad", "00000000-0000-0000-0000-000000000000",
                    "0011223-34455-6677-8899-aabbccddeeff", undefined]) reject({...ref, spriteGuid}, TypeError);
                for (const spriteSliceId of [-1, 0.5, Infinity, NaN, 4294967296]) reject({...ref, spriteSliceId}, RangeError);
                for (const value of [[], undefined, {}, {...ref, spriteSliceId:"0"}]) reject(value, TypeError);
            };
            globalThis.throwSprite = (lo, hi) => { ME.setImageSprite({lo, hi}, null); throw Error("abort Sprite"); };
        "# } else { r#"
            export default { onCanvasClick(ctx, count) {
                const ref = { spritePath:"assets/icons/雪.PNG", spriteGuid:"00112233-4455-6677-8899-aabbccddeeff", spriteSliceId:7 };
                ctx.setImageSprite(ctx.entity, count === 1 ? ref : null);
                ctx.setImageSprite(ctx.findEntityByName("plain"), ref);
                ctx.setImageSprite(null, ref);
                ref.spritePath = "assets/changed.png";
                ref.spriteSliceId = 12;
            } };
        "# };
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: executable_js.into(), source_map_v3: None, content_blake3: [1; 32] })
    }
}

#[test]
fn script_image_sprite_commits_owned_references_and_rolls_back_invalid_or_thrown_callbacks() {
    let mut app = me_app::App::new();
    app.add_plugin(ScriptPlugin);
    app.world.init_resource::<ScriptImageSpriteChanges>();
    let image = UiImage { color: [0.25; 4], draw_mode: me_base::SpriteDrawMode::Sliced, ..Default::default() };
    let actor = app.world.spawn((image.clone(), ScriptComponents::from_slots(vec![ScriptSlot {
        slot_id: 1, script_path: "assets/image.js".into(), ..Default::default()
    }], 2))).id();
    let plain = app.world.spawn(SceneName("plain".into())).id();
    let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), Some("assets/main.js".into())).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();

    call_canvas_entity_click(&mut app.world, actor, 1);
    let expected = UiImage { sprite_guid: Some("00112233445566778899aabbccddeeff".parse().unwrap()),
        sprite_path: "assets/icons/雪.PNG".into(), sprite_slice_id: 7, ..image.clone() };
    assert_eq!(app.world.get::<UiImage>(actor), Some(&expected));
    assert!(app.world.get::<UiImage>(plain).is_none());
    assert_eq!(app.world.resource::<ScriptImageSpriteChanges>().0, std::collections::BTreeSet::from([actor]));
    app.world.resource_mut::<ScriptImageSpriteChanges>().0.clear();
    call_canvas_entity_click(&mut app.world, actor, 1);
    for (callback, reason) in [("invalidSprite", "invalid host write"), ("throwSprite", "abort Sprite")] {
        let error = call_canvas_global_callback(&mut app.world, actor, callback, 1).unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(app.world.get::<UiImage>(actor), Some(&expected));
        assert!(app.world.resource::<ScriptImageSpriteChanges>().0.is_empty());
    }
    call_canvas_entity_click(&mut app.world, actor, 2);
    assert_eq!(app.world.get::<UiImage>(actor), Some(&image));
}
