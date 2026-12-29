# MEngine v2

[引擎交付结果](docs/implemented-capabilities.md) · [批次验证与历史查询](docs/testing-batches.md)

Pure Rust cross-platform game engine, dogfooded native editor (`me-ui`), and headless-first AI-Native control plane (`me-agent`).

- **Legacy v1 archive**: preserved permanently at git tag `v1-archive` and branch `codex/frostbound-realms`.
- **Architecture**: strictly acyclic Rust crate DAG, `bevy_ecs` / data-oriented ECS + 2D `SpaceGrid2D` + `RingDiffuseTable`, cooked binary asset streaming, executable DAG `RenderGraph` (`me-gpu` + `me-render`), physically ECS-free `me-ui` (`taffy` + `cosmic-text` + `wgpu` SDF/Quad), headless-first `me-agent` MCP control plane, and memory-safe binary-bridge TS/JS scripting.

## Windows Editor and Hub releases

To run a release on Windows x64, verify the download against `SHA256SUMS.txt` with `Get-FileHash`. Pick one installation path.

| Download | How to start |
| --- | --- |
| `MEngine-<key>.zip` | Extract the entire archive and run `MEngine\me-hub.exe`. Hub discovers the adjacent Editor, CLI and LAN-enabled Player. |
| `MEngine-Hub-<key>.zip` and `MEngine-Editor-<key>.me-engine.zip` | Extract the Hub archive, run `MEngine-Hub\me-hub.exe`, then choose **Installs → Import Offline Package…** and select the unopened Editor ZIP. |

Keep the installation folder intact. Create projects outside it. The offline package includes the matching Hub so either installation has the same file fingerprint. These packages are unsigned. Games exported by the CLI require the x64 VC runtime on the target PC. Web and Android exports require additional SDKs and the engine source tree.

### Build and verify locally

Use Windows x64, Git, Python 3.11+, Rust stable MSVC (tested with 1.100.1), and Visual Studio Build Tools with Desktop development with C++ and the x64 VC runtime. Commit engine changes first. Run the following commands from the repository root. Without npm, run `python -B scripts/test_release_windows.py` and `python -B scripts/release_windows.py`.

```powershell
npm run test:release
npm run release:windows
```

The [release script](scripts/release_windows.py) builds all four executables with Cargo's locked dependencies. It tests both installation paths with isolated Hub state, opens a new 3D project in the headless Editor, then exports and runs a Windows game. On success, `dist/releases/<key>/` contains the runnable `MEngine/` folder, three archives, `release.json` and `SHA256SUMS.txt`. The key includes the workspace version and Git revision. Use `npm run release:windows -- --revision rc.2` for another build of the same commit. Existing releases are preserved.

### GitHub Actions

The [Windows release workflow](.github/workflows/windows-release.yml) uploads the three archives and both metadata files as `windows-x64-release` on pushes to `release/windows/**`. Manual dispatch becomes available once the workflow is on the default branch. To prepare a release, push a tag named `mengine-v<workspace.package.version>` on a commit containing the workflow. The tag must match `Cargo.toml` exactly. The workflow verifies all four checksums and creates a **draft**. Review the files and release notes before publishing it on GitHub.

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
