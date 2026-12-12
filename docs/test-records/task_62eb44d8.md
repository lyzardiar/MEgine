# task_62eb44d8 · 2D CPU 粒子拖尾固定步与关闭回放

## 改动范围

- `crates/me-editor/src/headless_particles_2d/narrow/pt2.rs` 和 `narrow/pt2/author.rs` 扩展顶栏 Play、Pause、Step、Stop 的固定步对账，以及关闭后恢复 F3 暂停预览的断言。
- `crates/me-editor/src/headless_particles_2d/subemitters.rs` 和 `subemitters/trail_archive.rs` 扩展无头全局 Play 与真实 Editor 保存重开。旧档只读加载时核对场景和 sidecar 字节。保存后核对 GUID、Ready F0 和重播。
- `crates/me-player/src/args.rs`、`headless_capture.rs` 和 `crates/me-scene/src/particle_subemitter_evidence*` 扩展现有定步报告。记录实际 seed、发射器步号、历史采样步号、模拟空间及世界坐标、点预算、粒子状态和事件、实际 Quad、色带段、纹理键、编码顺序、色带上传实例数和 RGBA 指纹。
- `scripts/verify-particle-2d-trails.py` 生成正交源项目与 Scene sidecar，并在构建场景清单中启用 15 个夹具。脚本调用生产 `me-cli build`，以生成的场景 BIN 启动双方。旧档矩阵使用仓库中的 v72 BIN，由同一份场景数据生成缺字段 RON 和显式 `None` RON。报告写入 `tmp/docs-artifacts/`。

## 复跑命令

在平台分配的工作树根目录执行。`$bins` 包含同一候选的 `me-editor.exe`、`me-player.exe` 和 `me-cli.exe`。输出路径每次使用一个新目录。

```powershell
$out = 'tmp/docs-artifacts/task_62eb44d8/replay-next'
$bins = 'tmp/docs-artifacts/task_62eb44d8/pinned-bins'
crew-build -- python -B scripts/verify-particle-2d-trails.py --out $out --bin-dir $bins
```

仅生成源项目时省略 `--bin-dir`。完整回放的 `receipt.json` 记录二进制 SHA-256、逐命令退出码和对账步数。各 `*.log` 首行保留实际命令，各端逐步报告为同目录的 `*.json`。

## 实测和待复验

- 固定 Debug 候选完整回放退出 `0`。在上述命令中使用 `$out = 'tmp/docs-artifacts/task_62eb44d8/replay-pinned'`。44 条子命令均退出 `0`，生产 Cook 生成 15 个 BIN，Editor 探针 5 组通过、0 失败。双端共对账 105 个检查点，其中 95 个读取同一批 Cook BIN，10 个覆盖旧档 F0～F9。关闭路径的拖尾点、色带段和上传实例全为 0。
- 完整回执为 `tmp/docs-artifacts/task_62eb44d8/replay-pinned/receipt.json`，SHA-256 为 `7bb6fa294c5924b785b7b6b1b8adc6f727e63a254ff5fffc8acb171d5dbb2dfa`。同目录的 `editor-ui/summary.json`、`cook.log`、`Disable-*.json`、`Legacy-*.json` 记录分项证据。固定二进制 SHA-256 由回执记录。
- `python -B scripts/verify-particle-2d-trails.py --out tmp/docs-artifacts/task_62eb44d8/fixture-catalog` 退出 `0`，生成 15 个 RON 场景、15 个 sidecar 和对应场景清单。证据为 `tmp/docs-artifacts/task_62eb44d8/fixture-catalog/receipt.json`。
- 用已有 Debug Editor 和 Player 的基础粒子报告入口加载 15 个 RON 源场景，共 30 次退出 `0`。逐字段比较 F0～F4，共 75 个双端帧一致。命令使用 `--nographics --scene assets/scenes/<名称>.mscene.ron --frames 4` 与 `--verify-particles-2d-subemitters` 或 `--particle-2d-subemitters-report`。证据为 `fixture-catalog/source-check.json`、`fixture-catalog/source-player-check.json` 及逐场景报告。
- 用已有 Debug Player 的 `--headless-capture` 在正交源场景分别捕获 F3、F4，两次退出 `0`。F3 的四处 RGB 为 `(0,0,97)`、`(0,0,135)`、`(255,255,255)`、`(0,0,0)`，F4 的旧尾采样点为黑。证据为 `fixture-catalog/source-track-f3.log`、`source-track-f4.log` 及同名 PNG。
- 本任务 Debug Editor 的 `--nographics --verify-particles-2d tmp/docs-artifacts/task_62eb44d8/editor-probe --pt2` 退出 `0`，5 组通过。回执 `editor-probe/summary.json` 的 SHA-256 为 `43a9b0d9df5bac200e0a111e0f5561c6a5488c0f4070039140ab5646edfea52c`。16 个 RON 定向用例退出 `0`，见 `editor-cases/`。真实旧 BIN 保存重开后 Ready F0、GUID 相同，F0～F9 与保存前一致，见 `editor-archive/read.json` 和 `editor-archive/reopen.json`。
- Player 预热 F0 取样前复用现有离屏刷新。修复后首帧实际 seed 为 7，保留 3 点，绘制 1 Quad 和 2 段色带。生产 Cook 退出 `0`，生成 15 个 BIN。首次流水线退出 `1`，共享目录中另一候选的 Editor 拒绝新报告参数。见 `replay/receipt.json`、`replay/cook.log` 和 `replay/Track-editor.log`。
- 修复后的 Debug Player 对上述 BIN 定向回放全部退出 `0`。与 Editor 源 RON 报告逐字段对账 95 个检查点。旧 BIN、缺字段 RON、显式 `None` RON 和保存重开副本对账 F0～F9，拖尾点、色带段和上传实例全为 0。汇总校验退出 `0`，证据为 `split-comparison.json`、`editor-cases/`、`cooked-player-cases/` 和 `editor-archive/`。
- `git diff --check` 退出 `0`。
- 冻结 Release 双端复验由 `task_19172c0d` 执行。同设备像素指纹、合入拖尾前的候选对照、PT2-07 Sprite 遮盖和完整视觉走查在该批次验收。
