use super::*;
use crate::debug_rewrite::DEBUG_GLOBAL;
use rquickjs::{Context, Runtime};

fn module(js: &str) -> LoadedScriptModule {
    LoadedScriptModule { module_specifier: "assets/rewrite.js".into(), executable_js: js.into(), source_map_v3: None, content_blake3: [0; 32] }
}

#[test]
fn debug_rewrite_preserves_directives_asi_loops_labels_and_arrow_values() {
    let source = module(r#"#!/usr/bin/env js
"use strict"
function compute({x}, [y]) {
  let result = 0
  row: for (let i=0; i<3; ++i)
    if (i === 1) continue row
    else result += i
  const f = z => ({ value: x + y + z })
  try { result += f(1).value }
  finally { result *= 2 }
  return result
}
globalThis.output = compute({x: 4}, [5])
"#);
    let out = rewrite_script_module(&source, None, 40).unwrap();
    let vm = Runtime::new().unwrap();
    let context = Context::full(&vm).unwrap();
    context.with(|ctx| {
        ctx.eval::<(), _>(format!("globalThis[{DEBUG_GLOBAL:?}]={{bitmap:()=>[],control:[0],enter:()=>1,leave(){{}},site(){{}},caught(){{}},exception(){{}}}}")).unwrap();
        ctx.eval::<(), _>(out.javascript).unwrap_or_else(|err| panic!("{} {:?}", err, ctx.catch()));
        assert_eq!(ctx.globals().get::<_, i32>("output").unwrap(), 24);
    });
    let function = &out.module.functions[1];
    assert_eq!(function.name, "compute");
    assert_eq!(function.parameters, ["x", "y"]);
    let site = out.module.resolve(6, None).unwrap();
    assert!(site.locals.iter().any(|name| name == "i"));
}

#[test]
fn debug_rewrite_same_line_columns_and_same_function_snap() {
    let source = module("function a() {\n  // empty\n  const s = '✨'; s.length;\n}\nfunction b() {\n  return 2;\n}\n");
    let output = rewrite_script_module(&source, None, 40).unwrap();
    let first = output.module.resolve(2, None).unwrap();
    assert_eq!((first.location.line, first.location.col), (3, 3));
    let second = output.module.resolve(3, Some(4)).unwrap();
    assert_eq!((second.location.line, second.location.col), (3, 18));
    assert!(output.module.resolve(4, None).is_none());
    assert_eq!(output.module.resolve(5, None).unwrap().location.line, 6);
}
