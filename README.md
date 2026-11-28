# MEngine v2

Pure Rust cross-platform game engine, dogfooded native editor (`me-ui`), and headless-first AI-Native control plane (`me-agent`).

- **Legacy v1 archive**: preserved permanently at git tag `v1-archive` and branch `codex/frostbound-realms`.
- **Architecture**: strictly acyclic Rust crate DAG, `bevy_ecs` / data-oriented ECS + 2D `SpaceGrid2D` + `RingDiffuseTable`, cooked binary asset streaming, executable DAG `RenderGraph` (`me-gpu` + `me-render`), physically ECS-free `me-ui` (`taffy` + `cosmic-text` + `wgpu` SDF/Quad), headless-first `me-agent` MCP control plane, and memory-safe binary-bridge TS/JS scripting.

## Commit Integrity Checks

```powershell
python scripts/check-arch.py
npm run check:asset-meta
```
