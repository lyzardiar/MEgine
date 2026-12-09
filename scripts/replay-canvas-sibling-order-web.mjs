import { createRequire } from "node:module";
import { resolve } from "node:path";
import * as fixture from "../crates/me-ui-bridge/examples/canvas_sibling_order.mjs";

const glue = process.argv[2];
if (!glue) throw new Error("Pass the wasm-bindgen --target nodejs .js output path");
const { replay_canvas_sibling_order } = createRequire(import.meta.url)(resolve(glue));
console.log(`Web: ${replay_canvas_sibling_order(fixture)}`);
