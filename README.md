# MEngine v2

[引擎交付结果](docs/implemented-capabilities.md) · [批次验证与历史查询](docs/testing-batches.md)

Pure Rust cross-platform game engine, dogfooded native editor (`me-ui`), and headless-first AI-Native control plane (`me-agent`).

- **Legacy v1 archive**: preserved permanently at git tag `v1-archive` and branch `codex/frostbound-realms`.
- **Architecture**: strictly acyclic Rust crate DAG, `bevy_ecs` / data-oriented ECS + 2D `SpaceGrid2D` + `RingDiffuseTable`, cooked binary asset streaming, executable DAG `RenderGraph` (`me-gpu` + `me-render`), physically ECS-free `me-ui` (`taffy` + `cosmic-text` + `wgpu` SDF/Quad), headless-first `me-agent` MCP control plane, and memory-safe binary-bridge TS/JS scripting.

## Windows Editor and Hub releases

Download the [Windows x64 release](https://github.com/lyzardiar/MEgine/releases) and verify it before opening the files. Pick one installation path.

| Download | How to start |
| --- | --- |
| `MEngine-<key>.zip` | Extract the entire archive and run `MEngine\me-hub.exe`. Hub discovers the adjacent Editor, CLI and LAN-enabled Player. |
| `MEngine-Hub-<key>.zip` and `MEngine-Editor-<key>.me-engine.zip` | Extract the Hub archive, run `MEngine-Hub\me-hub.exe`, then choose **Installs → Import Offline Package…** and select the unopened Editor ZIP. |

Keep the installation folder intact. Create projects outside it. The offline package includes the matching Hub so either installation has the same file fingerprint. Games exported by the CLI require the x64 VC runtime on the target PC. Web and Android exports require additional SDKs and the engine source tree.

### Verify a signed release

MEngine uses a self-signed code signing certificate. Windows can report an unknown publisher. The timestamp verifies when each program was signed. It does not establish publisher identity. Check the [public certificate](releases/windows/MEngine-CodeSigning.cer) fingerprint independently. Verification does not require installing a trusted root.

SHA-256 fingerprint of the DER certificate is `561806EBEA565CAB939D5066076C6249C2CF5F4BC6E278D15D135623EF01C897`.

Use PowerShell 7.2+ from a trusted checkout containing the [updated verifier](scripts/windows_signing.ps1) and the release's signed checksum list. For `mengine-v2.0.0-alpha.0`, use commit `9e0ee60c` or a later revision containing this fix. The verifier reads the public certificate from the repository.

For one download, run `VerifyManifest` and compare its checksum entry with the file hash. For a complete release, place the three ZIP files, `release.json`, `SHA256SUMS.txt` and `SHA256SUMS.txt.p7s` in one directory and run `VerifyRelease`. GitHub's automatic source archives are outside the signed file set.

```powershell
$tag = 'mengine-v2.0.0-alpha.0'
pwsh -NoProfile -File scripts/windows_signing.ps1 -Action VerifyManifest -Directory "releases/windows/$tag"
Get-Content "releases/windows/$tag/SHA256SUMS.txt"
Get-FileHash -Algorithm SHA256 -Path .\downloads\*.zip
pwsh -NoProfile -File scripts/windows_signing.ps1 -Action VerifyRelease -Directory .\downloads
```

### Build and verify locally

Use Windows x64, Git, Python 3.11+, Rust stable MSVC (tested with 1.100.1), and Visual Studio Build Tools with Desktop development with C++ and the x64 VC runtime. Commit engine changes first. Run the following commands from the repository root. Without npm, run `python -B scripts/test_release_windows.py` and `python -B scripts/release_windows.py`.

```powershell
npm run test:release
npm run release:windows
```

The [release script](scripts/release_windows.py) builds all four executables with Cargo's locked dependencies. It tests both installation paths with isolated Hub state, opens a new 3D project in the headless Editor, then exports and runs a Windows game. On success, `dist/releases/<key>/` contains the runnable `MEngine/` folder, three archives, `release.json` and `SHA256SUMS.txt`. The key includes the workspace version and Git revision. Use `npm run release:windows -- --revision rc.2` for another build of the same commit. Existing releases are preserved.

### Sign and publish

For an official Windows build, use `npm run release:windows -- --sign --tag mengine-v2.0.0-alpha.0` with the current workspace version. This requires the Windows SDK signing tools, PowerShell 7.2+, the matching private key in `CurrentUser\My` and access to the DigiCert timestamp service. The script signs the four programs before packaging, then creates a detached CMS signature over `SHA256SUMS.txt`. Signing or verification errors stop publication.

Commit the exact `SHA256SUMS.txt` and `SHA256SUMS.txt.p7s` under `releases/windows/<tag>/`. Keep the public certificate in `releases/windows/` and the private key on the signing machine. Tag that commit. Upload only the six files listed above to the matching GitHub release. Do not attach source archives or a separate certificate. Verify the uploaded hashes before publishing.

### GitHub Actions

The [Windows release workflow](.github/workflows/windows-release.yml) checks the committed signature for a signed tag and skips rebuilding the packages. A `mengine-v<workspace.package.version>` tag without a signature directory creates an unsigned **draft**. Pushes to `release/windows/**` upload unsigned candidates as `windows-x64-release`. Manual dispatch becomes available once the workflow is on the default branch.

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
