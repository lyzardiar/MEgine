# task_310a3af8 · Sprite Mask 固定双端、Cook 与回放

验收依据为 [Sprite Mask 双档规格 §5](../designs/sprite-mask-2d.md#5-双端夹具与可失败真值)。本单只提交本记录。检查范围包括 `assets/sprite-mask-2d/`、`scripts/generate-sprite-mask-2d-fixture.py`、`scripts/verify-sprite-mask-mixed.py`、两端离屏探针、场景层级和归档读取差异。

## 固定候选

- Windows x64 MSVC Release 源码 `c555e6f45a76847f285bc9808bd46fbfbdbfdfe0`，Git tree `949e3b941b0a68df71468913ae2cde6674fa0440`。源码状态、配置、工具链、构建日志及三份产物指纹见本轮 `candidate.json`。
- 共享主工作区为 `G:/work/github/MEgine`。下文证据根 `$root` 为其 `tmp/docs-artifacts/testing-batches/sprite-mask-2d/task_310a3af8/`，`$new` 为 `$root/release-c555e6f`。二进制根为 `target/candidate-validation/c555e6f45a76847f285bc9808bd46fbfbdbfdfe0/windows-x64-release/`。
- `5873b45` 至当前候选的编译输入变化只有相机探针一行和共享层级遍历纳入 CameraStack2D，Cargo 清单、lock、Sprite Mask 夹具、Mixed 驱动和场景归档转换字节一致。由于层级同步参与常规加载，当前版本重新构建和冻结，两端重跑排序、常规帧及取证。此前案的驱动和经复核的历史回执继续复用。固定夹具以 26 项跟踪文件的 SHA-256 为准，生成检查覆盖 25 项生成文件。
- `1200d91`／`5a08bf4` 的 Cargo.lock 与本轮不同，两者源码差量、同一 Windows Release 目标、Rust/Cargo 1.100.1、thin LTO、16 codegen units、共享 target、环境配置及二进制均在 `input-audit.json` 记录。历史回执对应原清单和原二进制。
- 相机回归候选 `3420f5d` 对当前分支只有文档差异，两份产物及构建日志指纹已核对。该清单只冻结 Editor／Player，当前批次需有同次构建的 CLI，供正式 Cook 与独立包验证。

## 保留证据与复用范围

| 候选与回执 | 结果及限制 |
| --- | --- |
| `release-1200d91/{sm01-04,sm05,sm06-07}/summary.json` | 原 Player 72 帧、130 点为 0 LSB。原 Cook、重烘与导出均退出 0。保留原 Editor 双档静态像素、逐点赢家、蒙皮、SM-05 同会话和旧冻结回放、Mixed 同会话光照、提交归属、IM-06／12 与旧档精确双端取证缺项。旧 Editor 入口冒烟在 `release-5a08bf4/old-editor-entrypoint-smoke/receipt.json`。 |
| `release-5a08bf4/candidate.json` 和三个分组回执 | 三组共用 SHA-256 `224061fbd86c032742accbc5b2027fbaff8a6054b781ff715c5104cd38285052`。SM-01～04 的 144 帧／260 点和蒙皮 12 帧原回执在 `sm01-04/receipt.json`。SM-05 的 26 帧、130 点、41 个包载荷及旧 Editor 控制台缺片诊断限制见 `sm05/run-03/acceptance.json` 和 `commands.json`。SM-06／07 的原控制、旧档、独立 IM 10/10 与 Mixed Editor 输入失败见 `sm06-07/acceptance.json`。 |
| `release-5873b45/sm06-07/producer-243-acceptance.json` | SHA-256 `ada567608507c217b5bb0cb108cba2c402dace428f947a1099fe3aa33cb967ad`。SM-06 同会话四组与末步通过，SM-07 Mixed 关闭原 Editor 输入缺证。原驱动和汇总复核均为 0。复用旧档 16 组全帧零差及无世界遮罩事件、附件断言。MSCENE33 的颜色对照是空场景，带内容颜色回归以旧 RON 及 Legacy 绿色探针为准。归档转换、夹具及输入与该前案一致，当前层级差异限新增 CameraStack2D 参与者。 |

## Canvas 原遮罩断言

- 历史独立 IM-01～14 复用 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_3f81d152/f926fc8/receipt.json`。驱动退出 0，Editor 10/10、双端轨迹 31/31、21 步匹配。IM-01～05、07～11、13～14 沿用该台账，含 IM-10／14 焦点取消修复回执。IM-06／12 的 Mixed 状态在本单两档重新取证。
- CGE-UE-06 联验按 `docs/testing-batches.md` 复用 `task_18023c95` 与 `task_b6c4a67f`。MaskShown 投影点红色，关闭 Shadow 后黑色，MaskHidden 与无效果对照全帧一致，孔径、隐藏颜色及效果零模板写入断言通过。空覆盖分主体为 0／0／0／1。原版整组 `--compare` 退出 1，CGE-UE-06 定向通过，联验范围内 124/124、30 对全帧 0 LSB。原 20 条历史明细索引仍缺失，保留汇总和恢复的原断言组。两份原始回执路径和 SHA-256 见 `input-audit.json`。


## 构建与产物指纹

`crew-build -- pwsh -NoProfile -File "$new/freeze.ps1" $new` 退出 0。内部通过 PATH 执行 `cargo build --locked --offline --release -p me-editor -p me-player -p me-cli --message-format=json-render-diagnostics`，退出 0，受管并行度为 4。构建前后工作树干净。三份候选 `--engine-info` 均退出 0。Editor 编译有一条 `InspectorStatus` 未使用字段警告。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `8ac8464a5b1af2c1f79f8a89053b85d3edd3ff22ec1eb8e088e328eed8567bbc` |
| `build.jsonl` | `2099362108ed8dcaa3c844ce981df00ee021f6b3b55903b3cb3f8ec42d400863` |
| `me-editor.exe` | `e8a0d26cf15dfa682dc0b7d571c06be948a3d4b822fcbbc9ef8580839ac524f0` |
| `me-player.exe` | `52b4ba8c15b5706b6c9ab2b94c2245b04ec80da13cc47e89f3d397c45e6b52a9` |
| `me-cli.exe` | `25995dd34792c4b19377c0a19f1b7be6ca1f48034c49756da5b76c0d84691c94` |

## 本轮验收结果

| 检查 | 结果 |
| --- | --- |
| 夹具和复用审计 | `python -B scripts/generate-sprite-mask-2d-fixture.py check` 退出 0，25 个生成文件、6144 纹素及每档 99 条规格取样一致。真值 SHA-256 `fbcb8cf39b438d6372104ffb12239badefce2719f04df9fe3c9d80ba1265a919`。输入审核退出 0，证据见 `input-audit.json`。 |
| SM-01～04 静态矩阵及蒙皮 | SM-01 为 80 帧／80 点，SM-02 为 12 帧／36 点，SM-03 为 20 帧／80 点，SM-04 为 32 帧／64 点。144 帧及 260 个取样最大 0 LSB。两档九宫格／平铺共 8 个报告记录颜色遮罩，模板写入为 0。蒙皮 12 帧退出 0，四组覆盖分割误差为 0，模板写入为 0。蒙皮边缘的非黑像素计数，两档 Editor 的 Inside 各比 Player 多 1，覆盖分割在各端成立。 |
| SM-02 同会话 | 双端两档四组通过。接收者换序后 `(40,40)` 红变绿，孔 `(46,48)` 为黑。交换遮罩前后 `(54,48)` 的候选赢家由稳定 ID 12 切至 11，赢家切片由 2 切至 1。遮罩换序后的整帧差为 0 LSB。 |
| SM-05 同会话 | 双端两档四组通过。M1／M2 保留同一源 GUID 与切片 1／2，从第 0 页迁到第 1 页，采样代际由 1／2 增至 3／4。源回退为 5／6，恢复为 8／9，第 1 页恢复原发布。每组缺片诊断一次，重复次数为 0。换页、回退、恢复和两次旧冻帧末步均与换页前常规帧全帧差 0 LSB。 |
| SM-06 光照与回放 | 同一会话在 tick 2 切换同位置 Lit 接收者 21 与控制 22，四组均为 `[0,196,0,255]`，最大 0 LSB，拒绝点和 Unlit 的通过／拒绝颜色符合真值。逐接收者的光场切片、层秩、法线页均为 0，硬阴影各一项。两端两档均定位到 Tilemap 52 和粒子 53 的独立提交，末步与各自常规帧全帧 0 LSB。 |
| SM-07 旧档 | 新候选 12 次旧档离屏均退出 0。与 12 份旧基准按同宿主同适配器比对，加上四组 RON／BIN 对照，共 16 组全帧 0 LSB。所有新候选报告的世界遮罩事件和附件均为 0。带内容 Legacy RON 双端两档绿色真值通过，MSCENE33 二进制颜色对照为空场景。 |
| SM-07 Mixed | 12 次离屏均退出 0，含 10 次当前候选和 2 次原 Editor 负例复现。双端两档正常点击 `0→1→1`，真缺图 `0→0→0`。Editor 裁空当帧关闭，新增值回调为 0，外部下拉保持可选。IM-12 同冻帧深度 `1→2→2→2→1→0`，末步模板和末步画面差均为 0。CGE-UE-06 效果两档分别改变 1040／4442 个 Color0 像素，模板写入掩码为 0，Player 关闭效果对照仅移除对应深度 2 的零写入效果批。 |

| SM-05 离散 Cook 与独立包 | 38 条操作均退出 0，26 帧／130 点为 0 LSB，28 组全帧零差。移除 M2 后四组变化仅在预期的 M2 覆盖区，与显式禁用 M2 的对照全帧相同。切片 1～6 从第 0 页迁到第 1 页，重烘与封包的新发布代际各自登记。双端两档各输出一条 slice 2 缺片诊断，原件恢复后重回第 1 页。41 个包载荷逐文件复核，包内 Player SHA-256 与候选一致。两档从空目录启动默认 `Overlap.mscene.bin` 均退出 0，与同端未分发基线全帧一致。 |

Cook 初始第 0 页、重烘第 1 页和包内第 1 页 SHA-256 同为 `2e9986e193d0234694f8e71228d0df4c61370943309d7ce1ced690cab1b99822`。换页和封包的占位第 0 页为 `a1fa4a3835810d6014ea6f7abe0fd15fc42673ba428ae2692e31a2f16a60daaa`。同会话逐发布的页路径、BLAKE3、SHA-256 和采样代际见 `acceptance.json` 的 `host_cases`，离散发布代际及指纹见 `sm05/run-04/atlas.json`。

## 实际命令、退出码与证据

| 命令或驱动 | 退出码及证据（相对于 `$new`） |
| --- | --- |
| `crew-build -- pwsh -NoProfile -File "$new/run-headless.ps1" $new` | 0。下列 Python 驱动按表中参数运行。分别记录完整宿主 argv、cwd、退出码、帧和日志指纹，驱动退出汇总见 `run-exits.json`。 |
| `python -B "$new/audit-inputs.py"` | 0，候选、环境、夹具和 Canvas 历史回执见 `input-audit.json`。 |
| `python -B "$new/run-host.py"` | 0，Editor 和 Player 均以 `--nographics --verify-sprite-mask-evidence <输出> --no-gpu-timestamps` 启动。各退出 0，`host/receipt.json` 载有两端各四组检查点、适配器及原报告路径。 |
| `python -B "$new/sm01-04/run-matrix.py"` 与 `python -B "$new/sm01-04/run-skinned.py"` | 各 0。两端实际命令与帧在 `sm01-04/pixel-matrix.json`、`sm01-04/skinned.json`。Editor 用 `--nographics --canvas-stack-probe`，Player 用 `--headless-capture`。 |
| `python -B "$new/sm05/run-sm05.py" run-04` | 0，具体的两次 `crew-build -- <冻结 CLI> cook <隔离项目>`、受管 `build <隔离项目> --target windows --out <包目录>`、变异和双端命令见 `sm05/run-04/commands.json`。Cook 包路径为 `tmp/docs-artifacts/sprite-mask-2d/sm05-3103-run-04/pkg/`。 |
| `python -B "$new/sm05/verify-sm05.py" "$new/sm05/run-04"` | 最终 0。首次验证沿用旧 Editor 控制台诊断数为 0 的断言，实际为各 1 条，退出 1。原脚本 `sm05/verify-sm05-first.py` 及 `pipeline-exits-first.json` 保留。按日志确认后修正断言，从同一批原始帧、日志与载荷复核通过，证据见 `sm05/run-04/acceptance.json`。 |
| `python -B "$new/sm06-07/run-sm06.py" final-sm06` | 0，两端均退出 0。执行 `--nographics --verify-sprite-mask-evidence <输出> --case SM-06 --no-gpu-timestamps`，检查点、常规帧、控制帧和末步见 `sm06-07/final-sm06/receipt.json`。 |
| `python -B "$new/sm06-07/run-sm07.py" final-sm07` | 0，12 次宿主运行均退出 0。当前和历史失败复现命令及负例见 `sm06-07/final-sm07/{driver,receipt}.json`。 |
| `python -B "$new/sm06-07/run-legacy.py"` 与 `python -B "$new/sm06-07/run-legacy-truth.py"` | 各 0，旧档逐帧对照和命令见 `sm06-07/legacy-check/receipt.json`、`sm06-07/legacy-truth/receipt.json`。 |
| `python -B "$new/sm06-07/verify-subreceipts.py" final-sm06 final-sm07` 与 `python -B "$new/verify-final.py"` | 各 0。原始证据路径和核验指纹归档于 `sm06-07/acceptance.json`、总 `acceptance.json`。 |

## 签收与下游

SM-01～07 按 §5 通过。原始回执总索引 `$new/acceptance.json` SHA-256 为 `31932467ff473ab58fb5db30438556b75ae0f999459a9353a9a1ffe0962da4f1`。下游 `task_b41334c7` 使用本轮冻结的 `me-editor.exe` 和同一 `candidate.json`，其验收命令及产物身份见 `$new/handoff-task_b41334c7.json`。临时验证证据按上述共享路径保留。当前 Sprite Mask 验收范围已执行，旧档和历史 Canvas 的证据范围见上文。
