# 自适应平铺 Windows Debug Editor 回放验收

## 最终复测

**通过，SAT-U01～07 共 7 项通过、0 项失败、0 项未执行。** 范围为 `docs/designs/sprite-adaptive-tiling-ue.md` §4。使用 Windows Debug 默认特性、`x86_64-pc-windows-msvc` 和 Vulkan 离屏设备 AMD Radeon RX 6800 XT。

- 按最新验收批注签收 `27c8ee4ab9dc48967dcd759bf6a9144f83f4831d`，固定其复测源码 `8cf49b31a2c38978504296b80f1cc6309af677ee`。源码树为 `aab0d4909e295bc879ef1f4ed05c05420778d27f`，`Cargo.lock` SHA-256 为 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。远端 `rewrite/v2` 核对结果为 `2c8b73d7d4539f58115a9fad094f7fecc6c920e3`。
- 未找到对应的冻结产物，共享 target 中的 Editor 指纹也与前置回执不同。通过受管队列从固定源码快照构建一次，使用共享 target。源码解包和构建均退出 `0`，Cargo 用时 5 分 50 秒。冻结 Editor SHA-256 为 `2b46f34f0600302ba06beb52e6216a925b5509425f8e105e634a2e640e41cc63`，回放前后相同。
- 共享候选位于主工作区 `tmp/shared-debug-candidates/8cf49b3/`，含 `candidate.json` 与 `me-editor.exe`。本轮证据位于主工作区 `tmp/docs-artifacts/task_f4a66b1c/retest-20261212-031627/`。下列命令从任务工作树运行。

```powershell
$shared = 'G:/work/github/MEgine/tmp'
$record = "$shared/docs-artifacts/task_f4a66b1c/retest-20261212-031627"
$frozen = "$shared/shared-debug-candidates/8cf49b3"

# 本次构建命令。对应冻结候选存在时直接运行下方回放。
crew-build -- pwsh -NoProfile -ExecutionPolicy Bypass -File "$record/freeze.ps1" -Run $record -Frozen $frozen -Source "$PWD/tmp/docs-artifacts/task_f4a66b1c/source-8cf49b3"

# 使用新的证据目录复跑。replay.ps1 启动隐藏进程，参数为
# --verify-sprite-adaptive-tiling <新证据目录>/replay --nographics
$run = "$record-recheck"
New-Item -ItemType Directory -Path $run
pwsh -NoProfile -File "$record/replay.ps1" -Evidence $run -Editor "$frozen/me-editor.exe"
$LASTEXITCODE
python "$record/verify-artifacts.py" $run
$LASTEXITCODE
```

构建脚本执行 `cargo build --locked -p me-editor --bin me-editor --message-format=short --manifest-path <快照>/Cargo.toml`。本次回放及 Python 产物校验均退出 `0`。原始退出码见 `source.exit`、`debug-build.exit`、`replay.exit` 和 `verify-artifacts.exit`。

| 用例 | 判定 | 实测 |
| --- | --- | --- |
| SAT-U01 | 通过 | 新组件默认 Continuous、阈值 0.5。切换模式后恢复 0.75 和 21.5 × 14。字段显隐及 Canvas UiImage 边界通过。 |
| SAT-U02 | 通过 | 0、1、0.75 各提交一次，分别为 12、12、9 个 Game Quad。拒绝 7 次 Enter 和 1 次 Tab 非法提交，同值提交无新增事务。 |
| SAT-U03 | 通过 | 200 px 栏正反向焦点遍历通过。Tile Mode 的焦点和中心命中均为 `SpriteTileModePickBtn`，焦点矩形为 [688, 592, 184, 24]。Undo 隐藏轨道后焦点回到 Tile Mode，错误提示完整可见。 |
| SAT-U04 | 通过 | 拖动、释放、Undo 和 Redo 的 Game Quad 序列为 12 → 9 → 12 → 9。历史计数 4 → 5，四条取消路径产生零事务。 |
| SAT-U05 | 通过 | 双轴各五点，包括等号及相邻 f32。两组均为 9、9、12、12、12 个 Quad。PPU 8 等号为 12 个 Quad。Nearest / Linear 的图集与源图匹配，裁切重叠像素差均为零。 |
| SAT-U06 | 通过 | 压缩尺寸为 4、6、8 个 Quad，零尺寸为 0，空源中心和非法 Border 均为 4。上限和超限分别为 4096 和 1。非法尺寸回退结果与自然尺寸一致。 |
| SAT-U07 | 通过 | RON 和 BIN 均以 Sliced 冷开，阈值隐藏。切回 Tiled 恢复 Adaptive / 0.75、21.5 × 14 和 9 个 Quad。旧 RON 为 25 个 Quad，缺单字段 RON 分别为 16 和 12。冻结 MSCENE72 保留 X 镜像和 Continuous / 0.5，提交和追踪均为 176。176 个目标矩形、源像素、UV 和采样钳制均逐项复核通过。 |

- `replay/summary.json` SHA-256 为 `218514517c1236b2a25a4193e1255344338e483f19b272a4a534d5a9538bf96a`。
- 窄栏证据为 `replay/inspector-narrow-tile-focus.png` 和 `replay/inspector-narrow-invalid.png`，均为 880 × 640。拖动证据为 `replay/inspector-wide-drag.png` 和 `replay/game-drag.png`，分别为 1600 × 900 和 640 × 360。
- 保存与冷开归档位于 `replay/project/assets/`，含 `Adaptive-Hidden.mscene.ron`、`Adaptive-Hidden.mscene.bin` 和 `FrozenSpriteV72.mscene.bin`。冻结 BIN 与仓库夹具逐字节一致。`replay/frozen-bin-regions.json` SHA-256 为 `91c2644995cb7d95c5612514125e792116282f12c88c48f39024e44d0263bab8`。所有复核产物指纹见 `verify-artifacts.log`。

本轮覆盖单一 Vulkan 设备。Release、Native Player 及其他图形后端未纳入本单。

## 初次验收基线

验收未通过。SAT-U01、U02、U04、U05、U06 通过。SAT-U03、U07 失败。范围为 `docs/designs/sprite-adaptive-tiling-ue.md` §4 的 SAT-U01～07，使用 Windows Debug Editor 和 Vulkan 离屏设备 AMD Radeon RX 6800 XT。本单仅增加验收分片。

## 候选与复现

- 指定提交 `9873dd77a7543f7f6fea003166f30093c6073029`。远端 `rewrite/v2` 核对结果及构建工作树提交均为 `00df1a503c47d845f9ef3b52753b53f0663de328`。两提交的 Git 树均为 `ddf32d04dd7e2d748626e9396618167e8a91afdd`。`Cargo.lock` SHA-256 为 `b065295885fb2c3b00681d8efdd04f0524c17174a3465f3c92655e441f1e7f4f`。
- 共享 `target/debug/me-editor.exe` 的原依赖清单指向与候选源码有差异的 `task_30953215`，且未找到匹配的冻结 Debug 产物。使用 PATH 中的受管 Cargo 和共享 `target/` 构建一次。排队约 28 分钟，Cargo 报告 `dev` 编译用时 4 分 53 秒，退出 `0`。目标为 `x86_64-pc-windows-msvc`。
- 冻结产物位于 `G:/work/github/MEgine/tmp/shared-debug-candidates/9873dd7/me-editor.exe`，同目录保存 `candidate.json`。Editor SHA-256 为 `ed8a65ff8a670ad0be82f4f30a78b70355e8f5a99c5edb9ac72e4675ded2136c`，启动前复核一致。

```powershell
cargo build --locked -p me-editor --bin me-editor --message-format=short
$editor = 'G:/work/github/MEgine/tmp/shared-debug-candidates/9873dd7/me-editor.exe'
$out = 'tmp/docs-artifacts/task_f4a66b1c/replay-01' # 复跑时使用未创建的新目录
$p = Start-Process -FilePath $editor -ArgumentList @('--verify-sprite-adaptive-tiling', $out, '--nographics') -WindowStyle Hidden -Wait -PassThru
$p.ExitCode
```

回放退出 `1`。首条用例错误为 `expected focus SpriteTileModePickBtn, found Some("Fold_Sprite")`。`summary.json` SHA-256 为 `140f6b4587c3b84723612ef06c61adfd2790f29f22ebc0c3eb638c7a69a82a96`。

## 逐项结果

| 用例 | 判定 | 实测 |
| --- | --- | --- |
| SAT-U01 | 通过 | 字段显隐与默认值断言通过。切回 Adaptive 后恢复 `0.75` 和 `21.5 × 14`。360 px 栏的数值框宽 88 px，同排间距 8 px。 |
| SAT-U02 | 通过 | `0`、`1`、`0.75` 各提交一次，Game 分别为 `12 / 12 / 9` Quad。七项 Enter 和一项 Tab 非法输入拒绝，同值提交不增加事务。 |
| SAT-U03 | 失败 | 200 px 栏键盘回放期望焦点 `SpriteTileModePickBtn`，实测 `Fold_Sprite`。同一期望在脚本内有多个检查点，现有日志未标记命中点。用例在窄栏布局断言和抓帧前退出，`inspector-narrow-invalid.png` 未生成，后续状态未完成验证。 |
| SAT-U04 | 通过 | 草稿预览为 `0.75`，释放后历史计数由 `4` 到 `5`。拖动、撤销和重做的 Game Quad 序列为 `12 → 9 → 12 → 9`，四种取消路径通过。 |
| SAT-U05 | 通过 | 双轴门槛各执行五点，等号与相邻 `f32` 结果均为 `9 / 9 / 12 / 12 / 12` Quad。PPU `8` 等号为 `12` Quad。Nearest / Linear 的图集与源图比对及裁切重叠差异均为零。 |
| SAT-U06 | 通过 | 压缩尺寸为 `4 / 6 / 8` Quad，零尺寸为 `0`，空源中心及非法 Border 各为 `4`。合法上限与超限回退为 `4096 / 1`。 |
| SAT-U07 | 失败 | 新 RON 和 BIN 均完成保存与冷开。切回 Tiled 恢复 `Adaptive / 0.75`、`21.5 × 14` 和 `9` Quad。旧 RON 与缺单字段 RON 断言通过。冻结 MSCENE72 的 `Continuous / 0.5` 及 `GemWest_FlipX` 的 `176` 个 Game 提交 Quad 已通过前置断言。采集器实测 `352` 个追踪区域，期望 `176`。其后的逐 Quad 目标矩形、源像素、UV 和钳制断言未执行。 |

## 本地证据

证据根目录为 `tmp/docs-artifacts/task_f4a66b1c/`，已逐文件复核 SHA-256 并保留副本于 `G:/work/github/MEgine/tmp/docs-artifacts/task_f4a66b1c/`。

- `candidate.json`、`build.log`、`build-exit.txt`、`replay-01.stdout.log`、`replay-01.stderr.log`、`replay-01-exit.txt` 记录候选及真实退出结果。
- `replay-01/summary.json` 记录七项判定。拖动帧为 `replay-01/inspector-wide-drag.png`（1600 × 900）和 `replay-01/game-drag.png`（640 × 360）。
- 保存重开档案位于 `replay-01/project/assets/`。`Adaptive-Hidden.mscene.ron` SHA-256 为 `224286b7266c2ca9a8ddab60124917559204eabb6088bfb29f3f5a4adc25a421`，`Adaptive-Hidden.mscene.bin` SHA-256 为 `3b5ac9c0e8ab0217cd86aaf5c97ac8a4c37cd88193688c8e94ffc8729c2b8c0a`。`FrozenSpriteV72.mscene.bin` SHA-256 为 `3e753f7d50ce7e75e10c0895c4de57893fbea6cfe941a3cd4b1be2558e782549`，与仓库夹具一致。
