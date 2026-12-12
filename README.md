# MEngine v2

[引擎交付结果](docs/implemented-capabilities.md) · [批次验证与历史查询](docs/testing-batches.md)

Pure Rust cross-platform game engine, dogfooded native editor (`me-ui`), and headless-first AI-Native control plane (`me-agent`).

- **Legacy v1 archive**: preserved permanently at git tag `v1-archive` and branch `codex/frostbound-realms`.
- **Architecture**: strictly acyclic Rust crate DAG, `bevy_ecs` / data-oriented ECS + 2D `SpaceGrid2D` + `RingDiffuseTable`, cooked binary asset streaming, executable DAG `RenderGraph` (`me-gpu` + `me-render`), physically ECS-free `me-ui` (`taffy` + `cosmic-text` + `wgpu` SDF/Quad), headless-first `me-agent` MCP control plane, and memory-safe binary-bridge TS/JS scripting.

## Editor Without a Window

`me-editor --nographics` initializes the editor application, runs one edit tick, and exits. Pair it with `--capture-editor` for offscreen GPU screenshots or `--verify-urp-materials` for a same-process quality-tier reload check. These commands do not open an editor window.

```powershell
cargo run --locked --release -p me-editor -- --nographics --verify-urp-materials tmp/docs-artifacts/testing-batches/v2-batch-5/verify --mscene assets/abyssal-garden/scenes/Main.mscene --urp-tiers ultra,low,ultra
```

## Commit Integrity Checks

```powershell
python scripts/check-arch.py
npm run check:asset-meta
```
