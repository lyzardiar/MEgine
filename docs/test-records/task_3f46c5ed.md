# task_3f46c5ed · 2D 恒力

## 变更与验证范围

- `crates/me-physics/src/constant_force2d.rs` 和 `crates/me-physics/src/world2d/`。共享固定步按当前求解器角度转换局部力，在区域力之后分别提交质心线冲量和角冲量。覆盖 CF2-01～08。
- `crates/me-scene/src/format/`、`canvas_transaction.rs` 和 Prefab 差异路径。合并后 MSCENE71 持久化可选组件，兼容恒力和粒子环形缓冲各自写出的 MSCENE70；MSCENE69 和旧 RON 升级后保持恒力组件缺席。覆盖 CF2-09 以及 CF2-11 的归档和事务。
- `crates/me-editor/src/physics_2d/` 和 `headless_constant_force_2d_ue.rs`。覆盖双添加入口、单笔双组件撤销／重做、非法输入、孤立重开、两档宽度和 Play／Stop，验收编号 CF2-UE-01～08。
- `crates/me-scene/src/constant_force_2d_probe.rs`、Editor／Player 无头入口和 `scripts/verify-constant-force-2d.py`。作者项目和生产 Cook 使用同一套固定步真值，Player 入口要求二进制启动场景。

## 本次验证

| 命令 | 结果 |
| --- | --- |
| `git diff --check` | 退出 0 |
| `npm run check:arch` | 平台同步后退出 0，检查 26 个包 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <本任务 Rust 文件>` | 物理、归档和 Inspector 已做语法解析，退出 0 |
| `cargo test -q -p me-physics constant_force_` | 退出 0，7 通过，0 失败。覆盖 CF2-03 F0～F4 局部轴复算和分批步进、纯正扭矩、偏心质心、宿主类型、冻结、禁用、休眠、溢出和区域力叠加 |
| `python scripts/verify-constant-force-2d.py fixture --out tmp/docs-artifacts/task_3f46c5ed/authored` | 退出 0，生成作者项目 |
| `python scripts/verify-constant-force-2d.py fixture --legacy --out tmp/docs-artifacts/task_3f46c5ed/legacy-authored` | 退出 0，生成旧档项目 |
| `python scripts/verify-constant-force-2d.py compare <Editor 报告> <Player 报告>` | 合成报告相等时退出 0，比较 1 个变体和 1 个采样。F0 速度注入偏差时退出 1，定位至 CF2-03 spinning 的 F0 velocity。输入见本地 comparator-smoke-*.json 和 comparator-matching-player.json |
| `cargo test -q -p me-scene --lib constant_force` | 复跑退出 0，5 通过，0 失败。涵盖 MSCENE69 与旧 RON 读取、归档规范化、单笔双组件撤销、非法值零历史、孤立重开及 CF2-03 共享回放 |
| `cargo test -q -p me-editor constant_force_2d_inspector_replay` | 复跑退出 0，1 通过，0 失败。360 px 和 200 px 各通过 CF2-UE-01～08，共 16 个场景 |
| `cargo check -q -p me-player --message-format=short` | 复跑退出 0，Player 无头回放入口通过类型检查 |

以冻结 Editor `dd83e6e` 的后台归档入口检查旧 RON 和 BIN，两个读取命令均退出 0，规范化输出 SHA-256 均为 `5ced2913796f365494e12ab03c36245026ea8926445e95a076b1f020f0652a85`。旧二进制夹具 `crates/me-scene/src/format/fixtures/constant_force_2d_v69.mscene.bin` 的 SHA-256 为 `64210816af459aa4c92abc2425dca1ad7666f2dae48ac98ea71366fa0fbfd389`。

```powershell
$frozen = 'G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-editor.exe'
& $frozen --nographics --verify-sprite-skinning-2d-swap archive crates/me-scene/src/format/fixtures constant_force_2d_v69.mscene.ron tmp/docs-artifacts/task_3f46c5ed/legacy-v69/legacy-reader-ron-lf
& $frozen --nographics --verify-sprite-skinning-2d-swap archive crates/me-scene/src/format/fixtures constant_force_2d_v69.mscene.bin tmp/docs-artifacts/task_3f46c5ed/legacy-v69/legacy-reader-bin
```

Inspector 无头报告为 `tmp/docs-artifacts/task_3f46c5ed/inspector-test-33280/report.json`，SHA-256 为 `a1f7fda8c96c0eb13a3b2ae7e14aa32b7446e73ac105c901336bceca94acf02f`。

本地证据根目录为 `tmp/docs-artifacts/task_3f46c5ed/`。场景、Editor 和 Player 复跑在同一受管队列票据内串行执行，保留共享增量缓存。退出码见 `check-exits.txt`，执行输出见 `scene-check.log`、`editor-check.log` 和 `player-check.log`。

## 候选验收

由 task_0de86911 使用同源 Windows Release 候选执行生产 Cook、双端逐步对账和 360／200 px Inspector 离屏复核。报告和日志放入 `tmp/docs-artifacts/<验收任务ID>/`。对账重点是 Cook 后的 F0 作者状态、CF2-03 局部轴、CF2-09 旧档证据和两档 Inspector 的焦点及命中。

```powershell
$evidence = 'tmp/docs-artifacts/task_0de86911'
$candidate = '<冻结候选目录>'
$commit = '<候选源码提交>'
python scripts/verify-constant-force-2d.py fixture --out "$evidence/authored"
python scripts/verify-constant-force-2d.py fixture --legacy --out "$evidence/legacy-authored"
crew-build -- "$candidate/me-cli.exe" build "$evidence/authored" --target windows --out "$evidence/cooked"
& "$candidate/me-editor.exe" --nographics --verify-constant-force-2d "$evidence/editor.json" --constant-force-project "$evidence/authored" --constant-force-candidate $commit
& "$candidate/me-player.exe" --nographics --verify-constant-force-2d "$evidence/player.json" --constant-force-project "$evidence/cooked" --constant-force-candidate $commit
python scripts/verify-constant-force-2d.py compare "$evidence/editor.json" "$evidence/player.json"
& "$candidate/me-editor.exe" --nographics --verify-constant-force-2d-ue "$evidence/inspector.json"
```

旧档使用生成的旧 RON 项目及其生产 Cook 输出，双端命令增加 `--constant-force-legacy`，报告路径分开。

## 基线合并复核

- 已解决编辑器菜单和场景归档的冲突。MSCENE71 写入合并后的格式。MSCENE70 保留两种旧布局的读取分支。
- 对八个冲突及归档衔接文件运行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，语法解析退出 0。`git diff --cached --check` 退出 0，`git ls-files -u` 为空。
- 待批次验证。`cargo check -p me-editor --message-format=short` 和 `cargo test -q -p me-scene --lib mscene70_migrates_both_parent_layouts` 在受管构建队列中等待，本次无退出码。归档回归覆盖两个 MSCENE70 写入布局。
