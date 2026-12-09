# task_3f46c5ed · 2D 恒力

## 变更与验证范围

- `crates/me-physics/src/constant_force2d.rs` 和 `crates/me-physics/src/world2d/`。共享固定步按当前求解器角度转换局部力，在区域力之后分别提交质心线冲量和角冲量。覆盖 CF2-01～08。
- `crates/me-scene/src/format/`、`canvas_transaction.rs` 和 Prefab 差异路径。MSCENE70 持久化可选组件，MSCENE69 和旧 RON 升级后保持组件缺席。覆盖 CF2-09 以及 CF2-11 的归档和事务。
- `crates/me-editor/src/physics_2d/` 和 `headless_constant_force_2d_ue.rs`。覆盖双添加入口、单笔双组件撤销／重做、非法输入、孤立重开、两档宽度和 Play／Stop，验收编号 CF2-UE-01～08。
- `crates/me-scene/src/constant_force_2d_probe.rs`、Editor／Player 无头入口和 `scripts/verify-constant-force-2d.py`。作者项目和生产 Cook 使用同一套固定步真值，Player 入口要求二进制启动场景。

## 本次验证

| 命令 | 结果 |
| --- | --- |
| `git diff --check` | 退出 0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <本任务 Rust 文件>` | 物理、归档和 Inspector 已做语法解析，退出 0 |
| `cargo test -q -p me-physics constant_force_` | 退出 0，7 通过，0 失败。覆盖 CF2-03 F0～F4 局部轴复算和分批步进、纯正扭矩、偏心质心、宿主类型、冻结、禁用、休眠、溢出和区域力叠加 |
| `python scripts/verify-constant-force-2d.py fixture --out tmp/docs-artifacts/task_3f46c5ed/authored` | 退出 0，生成作者项目 |
| `python scripts/verify-constant-force-2d.py fixture --legacy --out tmp/docs-artifacts/task_3f46c5ed/legacy-authored` | 退出 0，生成旧档项目 |
| `cargo test -q -p me-scene --lib constant_force` | 首次退出 1，共享缓存命中旧 me-physics 元数据，已重投 |
| `cargo test -q -p me-editor constant_force_2d_inspector_replay` | 首次退出 1，共享回放的 Result 类型已补全，已重投 |
| `cargo check -p me-player --message-format=short` | 首次退出 1，共享缓存命中旧 me-physics 元数据，已重投 |

以冻结 Editor `dd83e6e` 的后台归档入口检查旧 RON 和 BIN，两个读取命令均退出 0，规范化输出 SHA-256 均为 `5ced2913796f365494e12ab03c36245026ea8926445e95a076b1f020f0652a85`。旧二进制夹具 `crates/me-scene/src/format/fixtures/constant_force_2d_v69.mscene.bin` 的 SHA-256 为 `64210816af459aa4c92abc2425dca1ad7666f2dae48ac98ea71366fa0fbfd389`。

```powershell
$frozen = 'G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-editor.exe'
& $frozen --nographics --verify-sprite-skinning-2d-swap archive crates/me-scene/src/format/fixtures constant_force_2d_v69.mscene.ron tmp/docs-artifacts/task_3f46c5ed/legacy-v69/legacy-reader-ron-lf
& $frozen --nographics --verify-sprite-skinning-2d-swap archive crates/me-scene/src/format/fixtures constant_force_2d_v69.mscene.bin tmp/docs-artifacts/task_3f46c5ed/legacy-v69/legacy-reader-bin
```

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
