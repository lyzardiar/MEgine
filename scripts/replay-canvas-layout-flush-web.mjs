import { mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve } from "node:path";

const [glue, output] = process.argv.slice(2);
if (!glue || !output) throw new Error("Pass the wasm-bindgen nodejs .js path and an output JSONL path");
const { replay_canvas_layout_flush } = createRequire(import.meta.url)(resolve(glue));
if (typeof replay_canvas_layout_flush !== "function") throw new Error("Build me-web-player with the canvas-layout-replay feature");

const jsonl = replay_canvas_layout_flush();
const rows = jsonl.trimEnd().split("\n").map((row) => JSON.parse(row));
const { stage, host, passed } = rows.at(-1);
if (stage !== "complete" || host !== "web-wasm" || passed !== 8) throw new Error("Missing Web WASM completion receipt");
mkdirSync(dirname(output), { recursive: true });
writeFileSync(output, jsonl);
console.log(`Web WASM CLF-01..08: ${passed}/8 passed, ${rows.length} receipts in ${output}`);
