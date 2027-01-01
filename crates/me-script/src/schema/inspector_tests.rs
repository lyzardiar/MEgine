use super::*;
use rquickjs::{Context, Runtime};

fn parse(js: &str, default: ScriptFieldValue) -> Result<ScriptFieldInspector, String> {
    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();
    ctx.with(|ctx| {
        let val: Value = ctx.eval(js).unwrap();
        parse_inspector(&ctx, val, &default).map_err(|_| {
            ctx.catch()
                .as_exception()
                .and_then(|e| e.message())
                .unwrap_or_default()
        })
    })
}

#[test]
fn parses_property_drawer_metadata_and_options() {
    let num = parse(
        "({ header: ' Stats ', space: 12.5, group: ' Combat / Damage ', slider: true, min: 0, max: 10, step: 0.5 })",
        ScriptFieldValue::F32(2.5),
    )
    .unwrap();
    assert_eq!(num.header.as_deref(), Some(" Stats "));
    assert_eq!(num.group.as_deref(), Some("Combat/Damage"));
    assert_eq!(num.space, 12.5);
    assert!(num.slider);
    assert_eq!(num.step, Some(0.5));
    assert!(!num.is_empty());
    assert!(num.accepts(&ScriptFieldValue::F32(5.0)));
    assert!(!num.accepts(&ScriptFieldValue::F32(11.0)));

    let str_opts = parse(
        "({ multiline: true, options: ['Fast', { label: 'Ultra Quality', value: 'Ultra' }] })",
        ScriptFieldValue::Str("Fast".into()),
    )
    .unwrap();
    assert!(str_opts.multiline);
    assert_eq!(str_opts.options.len(), 2);
    assert_eq!(
        str_opts.options[0],
        ScriptFieldOption {
            label: "Fast".into(),
            value: ScriptFieldValue::Str("Fast".into()),
        }
    );
    assert_eq!(
        str_opts.options[1],
        ScriptFieldOption {
            label: "Ultra Quality".into(),
            value: ScriptFieldValue::Str("Ultra".into()),
        }
    );
    assert!(str_opts.accepts(&ScriptFieldValue::Str("Ultra".into())));
    assert!(!str_opts.accepts(&ScriptFieldValue::Str("Low".into())));

    let int_opts = parse(
        "({ step: 2, options: [1, { label: 'Two', value: 2 }] })",
        ScriptFieldValue::I32(2),
    )
    .unwrap();
    assert_eq!(int_opts.step, Some(2.0));
    assert!(int_opts.accepts(&ScriptFieldValue::I32(1)));
    assert!(!int_opts.accepts(&ScriptFieldValue::I32(3)));

    let f32_opts = parse(
        "({ options: [0, 0.5, { label: 'One', value: 1.0 }] })",
        ScriptFieldValue::F32(-0.0),
    )
    .unwrap();
    assert!(f32_opts.accepts(&ScriptFieldValue::F32(0.0)));
    assert!(!f32_opts.accepts(&ScriptFieldValue::F32(2.0)));
}

#[test]
fn parses_unity_inspector_attributes_and_is_empty() {
    assert!(ScriptFieldInspector::default().is_empty());

    let hidden = parse("({ hideInInspector: true })", ScriptFieldValue::I32(1)).unwrap();
    assert!(hidden.hide_in_inspector);
    assert!(!hidden.is_empty());

    let hdr_direct = parse("({ hdr: true })", ScriptFieldValue::Color([1.0, 0.5, 0.2, 1.0])).unwrap();
    assert!(hdr_direct.hdr);
    assert!(!hdr_direct.is_empty());

    let hdr_usage = parse(
        "({ colorUsage: { hdr: true } })",
        ScriptFieldValue::ColorList(vec![[1.0; 4]]),
    )
    .unwrap();
    assert!(hdr_usage.hdr);

    let ta_default = parse("({ textArea: true })", ScriptFieldValue::Str(String::new())).unwrap();
    assert_eq!(ta_default.text_area, Some((3, 6)));
    assert!(!ta_default.is_empty());

    let ta_false = parse("({ textArea: false })", ScriptFieldValue::Str(String::new())).unwrap();
    assert_eq!(ta_false.text_area, None);
    assert!(ta_false.is_empty());

    let ta_clamped = parse("({ textArea: [0, 25] })", ScriptFieldValue::Str(String::new())).unwrap();
    assert_eq!(ta_clamped.text_area, Some((1, 20)));

    let ta_explicit = parse("({ textArea: [2, 8] })", ScriptFieldValue::Str(String::new())).unwrap();
    assert_eq!(ta_explicit.text_area, Some((2, 8)));
}

#[test]
fn rejects_invalid_property_drawer_metadata() {
    for (js, def) in [
        ("({ space: -1 })", ScriptFieldValue::F32(0.0)),
        ("({ space: 65 })", ScriptFieldValue::F32(0.0)),
        ("({ slider: true })", ScriptFieldValue::F32(0.0)),
        ("({ slider: true, min: 5, max: 5 })", ScriptFieldValue::F32(5.0)),
        ("({ slider: true, min: 0, max: 1 })", ScriptFieldValue::Bool(false)),
        ("({ step: 0 })", ScriptFieldValue::F32(0.0)),
        ("({ step: 0.5 })", ScriptFieldValue::I32(0)),
        ("({ multiline: true })", ScriptFieldValue::I32(0)),
        ("({ options: [] })", ScriptFieldValue::Str(String::new())),
        ("({ options: ['a', 'a'] })", ScriptFieldValue::Str("a".into())),
        ("({ options: ['a', 'b'] })", ScriptFieldValue::Str("c".into())),
        ("({ options: [true] })", ScriptFieldValue::Bool(true)),
        ("({ group: 'A//B' })", ScriptFieldValue::F32(0.0)),
        ("({ group: 'A/B/C/D' })", ScriptFieldValue::F32(0.0)),
        ("({ options: [{ label: '  ', value: 'a' }] })", ScriptFieldValue::Str("a".into())),
        ("({ options: ['', 'a'] })", ScriptFieldValue::Str("a".into())),
        ("({ options: ['   ', 'a'] })", ScriptFieldValue::Str("a".into())),
        ("({ min: 0, max: 5, options: [1, 10] })", ScriptFieldValue::I32(1)),
        ("({ min: 0, max: 1, options: [0, 1.5] })", ScriptFieldValue::F32(0.0)),
        ("({ hdr: true })", ScriptFieldValue::F32(0.0)),
        ("({ colorUsage: { hdr: true } })", ScriptFieldValue::Vec3([0.0; 3])),
        ("({ colorUsage: { hdr: false } })", ScriptFieldValue::I32(0)),
        ("({ colorUsage: true })", ScriptFieldValue::Color([1.0; 4])),
        ("({ textArea: true })", ScriptFieldValue::I32(0)),
        ("({ textArea: [6, 3] })", ScriptFieldValue::Str(String::new())),
        ("({ textArea: [3] })", ScriptFieldValue::Str(String::new())),
        ("({ textArea: [1, 2, 3] })", ScriptFieldValue::Str(String::new())),
        ("({ textArea: ['1', '3'] })", ScriptFieldValue::Str(String::new())),
        ("({ textArea: [NaN, 4] })", ScriptFieldValue::Str(String::new())),
        ("({ textArea: 3 })", ScriptFieldValue::Str(String::new())),
        (
            &format!("({{ options: [{}] }})", (0..65).map(|i| i.to_string()).collect::<Vec<_>>().join(",")),
            ScriptFieldValue::I32(0),
        ),
    ] {
        assert!(parse(js, def.clone()).is_err(), "expected error for {js} with {def:?}");
    }
}
