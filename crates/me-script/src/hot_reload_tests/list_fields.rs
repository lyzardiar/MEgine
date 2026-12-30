use super::*;
use ScriptFieldValue as Field;

fn saved(name: &str, value: Field) -> ScriptFieldEntry { ScriptFieldEntry { name: name.into(), value } }

#[test]
fn list_fields_enforce_the_wire_kind_and_item_limit_without_partial_edits() {
    for kind in ["bool", "i32", "f32", "vec2", "vec3", "color", "string", "entity", "asset"] {
        let ty = ScriptFieldType::parse(&format!("{kind}[]")).unwrap();
        let element = ty.element_type().unwrap();
        assert_eq!(element.as_str(), kind);
        let mut list = ty.empty_value();
        let value = element.empty_value();
        assert_eq!(ScriptFieldType::of(&list), ty);
        assert!(!list.list_push(ty.empty_value()));
        assert!(!list.list_set(0, value.clone()));
        for _ in 0..MAX_SCRIPT_LIST_LEN { assert!(list.list_push(value.clone())); }
        assert!(!list.list_push(value.clone()));
        assert!(!list.list_swap(0, MAX_SCRIPT_LIST_LEN));
        assert!(!list.list_remove(usize::MAX));
        assert!(list.list_swap(0, MAX_SCRIPT_LIST_LEN - 1));
        assert!(list.list_remove(0));
        assert!(list.list_set(1, value.clone()));
        assert_eq!(list.list_get(1), Some(value));
        assert_eq!(list.list_len(), Some(MAX_SCRIPT_LIST_LEN - 1));
        assert_eq!(list.list_get(MAX_SCRIPT_LIST_LEN - 1), None);
    }
    assert_eq!(ScriptFieldType::parse("entity[][]"), None);
    for kind in ScriptComponentType::ALL { assert_eq!(ScriptComponentType::parse(kind.as_str()), Some(kind)); }
}

#[test]
fn list_fields_reject_invalid_defaults_before_activation() {
    let project = Project::new();
    let mut cache = ScriptSchemaCache::new(project.root()).unwrap();
    for (ty, value) in [
        ("bool[]", "[false, 1]"), ("string[]", "[, 'x']"), ("i32[]", "[[3]]"), ("f32[]", "null"),
        ("i32[]", "[1.5]"), ("i32[]", "[-2147483649]"), ("i32[]", "[NaN]"), ("f32[]", "[1e50]"), ("f32[]", "[Infinity]"),
        ("entity[]", "[0, -2]"), ("entity[]", "[undefined]"), ("bool[][]", "[]"), ("vec3[]", "[[0, 1]]"),
        ("asset[]", "[[]]"), ("asset[]", "[{path:'../not-an-asset'}]"), ("i32[]", "Array(257).fill(1)"),
    ] {
        project.write("lists.js", &format!("export default {{fields:{{items:{{type:'{ty}',default:{value}}}}}}};"));
        assert!(cache.query(None, "lists.js").is_err(), "accepted {ty}: {value}");
    }
}

#[test]
fn list_fields_repair_saved_elements_in_place_but_reject_invalid_reload() {
    let project = Project::new();
    project.write("lists.js", r#"export default {fields:{
        colors:{type:'color[]',default:[[0,0,0,1]]}, entries:{type:'asset[]',default:[{path:'assets/a.png'}]},
        flags:{type:'bool[]',default:Array(256).fill(false)}
    }};"#);
    let schema = query_script_schema(project.root(), None, "lists.js").unwrap();
    let fields = [
        saved("colors", Field::ColorList(vec![[f32::NAN, -1.0, 4.0, 0.5], [f32::INFINITY; 4]])),
        saved("entries", Field::AssetList(vec![ScriptAssetItem { guid: None, path: "../bad".into() }, ScriptAssetItem::default()])),
    ];
    let (merged, warnings) = schema.merged(&fields);
    assert_eq!(warnings.len(), 2);
    assert_eq!(merged[0].value, Field::ColorList(vec![[0.0, 0.0, 1.0, 0.5], [1.0; 4]]));
    assert_eq!(merged[1].value.asset_refs().collect::<Vec<_>>(), [(None, "assets/a.png"), (None, "")]);
    assert_eq!(merged[2].value.list_len(), Some(MAX_SCRIPT_LIST_LEN));
    assert!(schema.merge_for_reload(&fields).is_err());
    assert!(schema.validate_data_overrides(&[fields[1].clone(), fields[1].clone()]).is_err());
    let oversized = [saved("flags", Field::BoolList(vec![false; MAX_SCRIPT_LIST_LEN + 1]))];
    assert!(schema.validate_data_overrides(&oversized).is_err());
    assert!(schema.merge_for_reload(&oversized).is_err());
}

#[test]
fn list_fields_keep_entity_holes_and_rebind_only_stable_references() {
    let project = Project::new();
    project.write("lists.js", r#"export default {
        fields: {items:{type:'entity[]'}, icons:{type:'asset[]',default:[null,{path:'assets/a.png'}]},
            values:{type:'vec3[]',default:[[1,2,3]]}, names:{type:'string[]',default:['节点']}},
        onFixedUpdate(ctx) {
            if (this.items.length !== 4 || this.icons[0] !== null || this.icons[1].path !== 'assets/a.png'
                || !Object.isFrozen(this.icons[1]) || this.values[0][2] !== 3 || this.names[0] !== '节点') throw Error('list injection');
            ctx.log.info(this.items.map(e => e === null ? '-' : Object.isFrozen(e) ? ctx.getText(e) : 'unfrozen').join('/'));
        }
    };"#);
    let mut app = app();
    let target = |world: &mut World, name: &'static str| {
        let mut scene = TestScene::new(name, 2);
        scene.text = name.into();
        world.spawn((scene, LocalTransform::IDENTITY)).id()
    };
    let first = target(&mut app.world, "first");
    let mut assignment = slot(1, "lists.js");
    assignment.fields.push(saved("items", Field::EntityList(vec![ScriptEntityRef::Entity(2), ScriptEntityRef::Unassigned,
        ScriptEntityRef::bind_stable(first, 2), ScriptEntityRef::Missing(2)])));
    spawn(&mut app.world, "owner", 1, assignment);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["first/-/first/-"]);
    app.world.despawn(first);
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["-/-/-/-"]);
    target(&mut app.world, "second");
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["second/-/-/-"]);
}

#[test]
fn hr_list_fields_preserve_the_live_instance_after_incompatible_reload() {
    let project = Project::new();
    let source = r#"export default {fields:{items:{type:'i32[]'}}, reloadState:{counter:'number'}, counter:0,
        onFixedUpdate(ctx) { ctx.log.info('old:' + this.items.join(',') + ':' + ++this.counter); }
    };"#;
    project.write("lists.js", source);
    let mut app = app();
    let mut assignment = slot(1, "lists.js");
    assignment.fields.push(saved("items", Field::I32List(vec![7, 2, 9])));
    let owner = spawn(&mut app.world, "owner", 1, assignment);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["old:7,2,9:1"]);
    project.write("lists.js", &source.replace("i32[]", "string[]"));
    observe(&mut app, false);
    app.tick_fixed_once();
    stage(&mut app, ScriptReloadStage::PrepareSlot, owner);
    assert_eq!(trace(&mut app.world).last().unwrap(), "old:7,2,9:2");
    project.write("lists.js", &source.replace("old:", "new:"));
    observe(&mut app, false);
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["new:7,2,9:3"]);
}
