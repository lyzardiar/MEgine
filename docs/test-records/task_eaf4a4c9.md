# 自适应平铺窄栏焦点与旧档回放

## 变更范围

- `crates/me-editor/src/inspector_2d/adaptive.rs`、`crates/me-editor/src/inspector_2d_actions.rs` 按当前 Sprite 模式遍历平铺字段，并按新布局滚动到焦点。
- `crates/me-render/src/frame_2d.rs`、`crates/me-render/src/sprite_pass.rs` 只在帧报告采集阶段记录区域。冻结预览另一次编码原来写入同一追踪订阅，令报告中的 176 个提交实例对应 352 条区域事件。
- `crates/me-editor/src/headless_sprite_adaptive_tiling.rs`、`crates/me-editor/src/headless_sprite_adaptive_tiling/author.rs` 增加窄栏焦点命中和关键帧，以及冻结 BIN 的逐 Quad 证据。保留 RON、BIN 保存冷开、旧 RON 和缺单字段 RON 的覆盖。
- `crates/me-editor/src/headless_lighting_2d.rs` 让无头点击从焦点自动滚动后的偏移继续滚动。

## 基线复现

前置记录由 `git show 20057bf:docs/test-records/task_f4a66b1c.md` 读取。使用其中的冻结 Debug Editor 离屏运行同一回放入口。退出 `1`，共 5 通过、2 失败。SAT-U03 焦点为 `Fold_Sprite`。SAT-U07 提交 176 个 Quad，追踪 352 条。`baseline/summary.json` 的 SHA-256 为 `140f6b4587c3b84723612ef06c61adfd2790f29f22ebc0c3eb638c7a69a82a96`。

对 7 个修改的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，语法解析均退出 `0`。`git diff --check` 退出 `0`。

## 定向复测

源码候选 `8cf49b31a2c38978504296b80f1cc6309af677ee` 包含修复 `12da103`、前置编译修复 `01f69df` 和前置测试记录 `f784a2b`。早期两次构建均退出 `101`，共享产物缺少 `MixerCompressorDef` 和 `MixerGroupDef::compressor`。原始日志与退出码为证据根目录下的 `build.log`、`build-exit.txt`、`retry-build.log` 和 `retry-build-exit.txt`。

证据根目录为主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_eaf4a4c9/`。本轮证据位于其下的 `retest-20261212-022440/`。从任务工作树执行以下命令。重跑时为 `$run` 创建新的同级目录。

```powershell
$record = 'G:/work/github/MEgine/tmp/docs-artifacts/task_eaf4a4c9/retest-20261212-022440'
$run = "$record-recheck"
New-Item -ItemType Directory -Path $run
crew-build -- pwsh -NoProfile -ExecutionPolicy Bypass -File "$record/verify.ps1" -Evidence $run
$LASTEXITCODE
python "$record/verify-artifacts.py" $run
$LASTEXITCODE
```

`verify.ps1` 沿用 `task_315373db` 的方法，在队列内刷新 `me-base`、`me-nav` 和 `me-project` 对应输入的修改时间。刷新前后源码 SHA-256 一致。脚本使用平台共享 `target/`，执行 `cargo build --locked -p me-editor --bin me-editor --message-format=short`，再将 `$env:CARGO_TARGET_DIR/debug/me-editor.exe` 以隐藏进程启动，参数为 `--verify-sprite-adaptive-tiling <新证据目录>/replay --nographics`。

| 验证项 | 实测结果 | 证据 |
| --- | --- | --- |
| 单包 Debug 构建 | 退出 `0`，`me-project` 已重新编译。Cargo 用时 4 分 54 秒。 | `debug-build.log`、`debug-build.exit`、`refresh-dependencies.log` |
| 无头回放 | 退出 `0`，SAT-U01～U07 共 7 项通过、0 项失败。后端为 Vulkan，设备为 AMD Radeon RX 6800 XT。 | `replay.exit`、`replay.stdout.log`、`replay/summary.json` |
| SAT-U03 | Inspector 实测 200 px。Tab 焦点和中心命中均为 `SpriteTileModePickBtn`。焦点矩形为 `[688, 592, 184, 24]`，正反向遍历及 Undo 焦点回退通过。错误提示在该宽度单行完整显示。两张离屏关键帧均为 880×640。 | `replay/inspector-narrow-tile-focus.png`、`replay/inspector-narrow-invalid.png` |
| SAT-U07 新 RON 冷开 | 新建 Editor 实例以 Sliced 打开，阈值保持隐藏。切回 Tiled 后恢复 `Adaptive / 0.75`、`21.5×14` 和 9 个 Game Quad。 | `replay/project/assets/Adaptive-Hidden.mscene.ron`、`replay/summary.json` |
| SAT-U07 新 BIN 冷开 | 新建 Editor 实例以 Sliced 打开，阈值保持隐藏。切回 Tiled 后恢复 `Adaptive / 0.75`、`21.5×14` 和 9 个 Game Quad。 | `replay/project/assets/Adaptive-Hidden.mscene.bin`、`replay/summary.json` |
| SAT-U07 旧档 | 旧 RON 恢复 `Continuous / 0.5`，提交 25 个 Quad。两个仅缺一字段的 RON 分别提交 16 和 12 个 Quad。冻结 MSCENE72 保留 X 镜像，恢复 `Continuous / 0.5`，Game 提交和区域追踪均为 176。逐项通过 176 个目标矩形、176 组源像素、176 组 UV、176 组采样钳制。 | `replay/project/assets/FrozenSpriteV72.mscene.bin`、`replay/frozen-bin-regions.json`、`replay/summary.json` |
| 产物复核 | Python 脚本退出 `0`。核对帧尺寸、冷开归档、冻结夹具字节一致性及 16×11 网格的全部四类数据。 | `verify-artifacts.py`、`verify-artifacts.log`、`verify-artifacts.exit` |

回放前后 Editor SHA-256 均为 `d06c19d952361f5a4259b398c25478f72704ea51e588bbfa32320faf36881325`。`replay/summary.json` SHA-256 为 `218514517c1236b2a25a4193e1255344338e483f19b272a4a534d5a9538bf96a`。`replay/frozen-bin-regions.json` SHA-256 为 `91c2644995cb7d95c5612514125e792116282f12c88c48f39024e44d0263bab8`。其余产物指纹见 `verify-artifacts.log`。

SAT-U03 与 SAT-U07 定向验收通过，放行 `task_f4a66b1c`。本轮使用 Windows Debug 和单一 Vulkan 设备。Release 与其他图形后端待批次验证。
