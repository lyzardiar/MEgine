# task_62cf03c6 — SpriteSwap 验收输入核查

- 基线提交：`e289dba195f960258453a41a5c92a13ebc9c58b0`；场景最后修改提交 `4ce3b86ad77bb59556bfc122ca29accad7ff3b99`。
- 旧 RON：`assets/canvas-standard-controls/scenes/Main.mscene.ron`，schema_version 15，SHA-256 `5a1d6c1a1c83b64138d4d3f2ee887f69ad357d20fc502b8189ff9814b165f0cf`。原文件为已有基线输入，并未冻结其渲染输出。
- 可复用输入：`assets/canvas-standard-controls/repros/events-720p.ron`，SHA-256 `2816d19477b87e6bc78f5ec6e9d59384de8c665b7ae57a7aa65f41a67763382f`；配套 `events-540p.ron`、`steps-truth.json`、`events-truth.txt`。逻辑步 12 切换互斥组、13 再次点击、14 切换独立开关、15–16 键盘长按、23 点击 Button；详细事件及计数以原回放与真值文件为准。这些输入不是五态 SpriteSwap 专用验收回放。
- 执行 `crew-build -- python scripts/check-canvas-standard-controls.py --static`，退出码 0，输出 `Fixture: 33 steps, 68 input frames at both sizes, 29 log lines, 6 tracked sidecar pairs`。此检查仅核对固定输入、日志、sidecar 与缩放，未运行渲染或双端。
- 候选：本工作树 `tmp/shared-release-candidates/` 下未发现候选，未取得 Editor/Player 二进制指纹；不得将提交哈希当作二进制指纹。
- 未完成：原创建图及相邻切片、SpriteSwap 场景和覆盖 SS-01～SS-05 的逐步 RGBA/交互真值、旧场景变更前冻结 BIN、ColorTint 各态基线帧。现有旧 RON 与通用回放不足以直接完成冻结候选验收；不得将静态检查通过解释为像素或交互验收通过。须补建夹具并使用变更前二进制生成 BIN 与离屏帧，再登记指纹和逐步真值。

## 返工补充（变更前基线）

- 在基线源码提交 `31a3f503d539d1f7f35a52d0d1ff40ef91ebbed0` 执行 `cargo build --release -p me-editor -p me-player --message-format=short`，退出码 0；共享 target 的 Editor SHA-256 `0dd766d04bf054572b8f12bf3bf279f6d73f6463e8b904149699b3ac0d95d70c`，Player SHA-256 `1c0891af7f6b3ab77be89957c03933e0711d465fdec7ce6032bd229e7a30f313`。这两个指纹记录已测二进制，不能假设共享 target 之后不会被覆盖。设备 AMD Radeon RX 6800 XT / Vulkan，驱动 26.11.2。
- `python scripts/check-canvas-standard-controls.py --editor "$env:CARGO_TARGET_DIR/release/me-editor.exe" --player "$env:CARGO_TARGET_DIR/release/me-player.exe"` 退出码 0：Editor 6 组、双端两分辨率 33 步及 29 条事件、E09 和 14 个命令通过。该命令先生成 `tmp/docs-artifacts/testing-batches/canvas-standard-controls/editor/project`，供下述脚本使用。
- `assets/canvas-sprite-swap/Legacy.mscene.bin` 是上述变更前 Editor 将标准控件场景保存并验证往返的 MSCENE52 BIN，SHA-256 `58c9a3e59e54eb3f52b21959f21597f85ba2f822a1b60b093bf1d887aaf5d893`。原 RON 版本与指纹见上文。
- `assets/canvas-sprite-swap/legacy-events.ron` 及 `scripts/capture-canvas-sprite-swap-legacy.py`：在 1280×720 对旧 RON／BIN 分别重放 0–13 步；命令 `python scripts/capture-canvas-sprite-swap-legacy.py` 退出码 0，14 步的 Button `[600,180,960,260]`、Toggle 目标 `[84,500,108,524]`、勾选图 `[89,505,103,519]`，每步对比差异像素 0，Button/Toggle 事件日志一致。每步 PNG、日志、ROI 原始 RGBA 哈希与差异统计在 `tmp/docs-artifacts/sprite-swap-legacy/`，报告 SHA-256 `630e7f4c05fd56499b810dc10037f3595563d1b5abd5d4efb372a7bc50f5b282`。ROI 坐标为左上含、右下不含。
- `assets/canvas-sprite-swap/states.png` 和图集／sidecar 提供 15 个相邻 16×16 独色切片；`source-rgba.txt` 逐项标出源纹理 RGBA。Pillow 像素检查通过：15 切片全部独色、互不相同，图集含 15 项。源纹理 RGBA 不等同 GPU 输出真值。
- 仍未完成：SpriteSwap 实际场景及可执行槽位配置、五态完整回放和逐步输出 RGBA 真值、禁用态旧版采集、坏引用／切片恢复／图集重打包、遮罩与 Alpha Hit、Inspector 撤销及 Camera/World 样本。该批证据不能判定 SS-01～SS-05 全部通过；现有状态不能直接作为完整冻结候选验收夹具。

## 禁用态补采（旧 RON 派生）

- `crew-build -- python scripts/capture-canvas-sprite-swap-disabled-legacy.py`，退出码 0；1280×720，变更前 Player SHA-256 `1c0891af7f6b3ab77be89957c03933e0711d465fdec7ce6032bd229e7a30f313`。脚本校验原场景与 Player 指纹，从旧 RON 派生两个场景，将 Button 和 Mute Toggle 设为不可交互，分别采集 Toggle Off/On 的初始帧；不改原场景。生成场景与报告均不纳入 Git。
- 步 `disabled-0-initial`：Button ROI `[600,180,960,260]` 原始 RGBA SHA-256 `790922a0288da9405d8435d5fc613e4cf910bc016c225efa2215edaeedf6e0c0`；Toggle 目标 `[84,500,108,524]` 为 `dd1d3302ee61d2851cf7763e36fd5d00251a922e2b0e2b92f5fce74f89c7d09a`；勾选图 `[89,505,103,519]` 为 `34fb75e1f2147267d0d7258e993aaf3b93405b5cc2eb73aea8b2e84f52c1b6f7`。
- 步 `disabled-1-initial`：Button 同上；Toggle 目标为 `e31dcfd798b12efdf44c05659cbe8a94bce5afefc8aaa271cdcb71440c3aec73`，勾选图为 `07870bd1288992f2568f47ac287028e28d10979efdaca28bc55bd380882379b6`。坐标左上含、右下不含；原始帧、日志及逐步报告在 `tmp/docs-artifacts/sprite-swap-legacy-disabled/`，报告 SHA-256 `381b43a1056bfe47d7af900c3ae8e90367549b2d1ad2874cfb523f1d70121243`。
- 与 `task_3036e1d3` 工作树核对的待合入字段：Button `transition`、`sprites`；Toggle 另有 `on_sprites`；槽字段为 `normal`、`hovered`、`focused`、`pressed`、`disabled`。该实现核对时尚未提交到本分支，字段以最终合入版本为准。
- 待补：冻结 BIN 的禁用态、候选回放与比较，以及 SS-02～05 的专用场景、逐步期望引用／事件／输出 ROI 真值、资源恢复与重打包、Alpha Hit／遮罩、Inspector 事务、Camera／World 输入。本次两帧并不能替代这些验收；不应交给候选单作为完整夹具。

## 禁用态 BIN 及状态场景补充

- 新增 `assets/canvas-sprite-swap/LegacyDisabled-0.mscene.bin`（Off，SHA-256 `e89f83b307ece14b69a282f6ff61ab2249d1e1d431f9a5b83f681c2a72a5ee79`）和 `LegacyDisabled-1.mscene.bin`（On，`a1b155679cffc4e11f9ccf0135fa7a82ca46268b3c23466ec769968c8eb3a0be`），各有独立 sidecar；保留原冻结 BIN。变更前 Editor 从上节的派生 RON 生成并验证存档往返，再用变更前 Player 离屏采样。`crew-build -- python scripts/capture-canvas-sprite-swap-disabled-bin.py` 退出 0；Off/On 的 Button、Toggle 目标和勾选图共 6 个 ROI 与对应 RON 帧均为差异像素 0、最大通道差 0。逐 ROI 指纹与日志在 `tmp/docs-artifacts/sprite-swap-legacy-disabled-bin/`，报告 SHA-256 `b47d99fbfc1d63b62c701d31d4d614d6f728959408f91993f8a26fbc59015dad`。
- 旧 Editor 的标准控件验证进程两次均退出 101：存档往返所在 group 1 和 group 2 已通过；后续默认交互回放仍按原场景真值检查，Off 在第 14 步预期聚焦已禁用的 Mute，On 在第 0 步预期 Mute 为 Off，分别断言失败。该结果不是完整 Editor 验证通过；见 `editor-0.log`、`editor-1.log`。
- `assets/canvas-sprite-swap/States.mscene.ron` 基于旧场景按 `466d32b` 字段配置 Button 切片 1–5、Toggle Off 6–10、On 11–15；`scripts/capture-canvas-sprite-swap-states.py` 可用指定 Player、项目和输出目录逐前缀抓取既有 0–13 步的 ROI 哈希与事件观察值。场景及脚本静态语法和槽位编号检查通过；观察值不是独立真值，场景尚未完成候选运行预检。
- 在 `task_3036e1d3` 工作树执行 `cargo build -p me-player --message-format=short`，等待受管构建队列期间手动中止，退出码 1；无构建及运行结论。
- 仍待：完整五态逐步实际引用、事件与独立输出真值，资源失败与恢复、重新打包、Alpha Hit／遮罩、Inspector 事务、Camera／World 样本及正式双端比较。已有状态场景和回放不可作为完整 SS-02～05 验收夹具。

## SS-03 探针接入及复核

- 从子单提交 `7312166fa2a4c20950544a3d69b2583a6051e111` 接入 `crates/me-ui-bridge/src/ss03_reference_tests.rs` 和 `scripts/ss03-replay.py`，在 `lib.rs` 注册测试。探针覆盖 On 空槽按同态共用槽回退、共用槽不可用时作者图回退、资源恢复和无效目标；离屏脚本的作者图对照只有在可用槽阳性对照通过时才有效。它们均不替代独立输出 RGBA 真值或完整 SS-03 验收。
- `python -B -m py_compile scripts/ss03-replay.py` 退出 0。`cargo test -q -p me-ui-bridge --lib ss03_ --message-format=short` 在受管队列等待超过 4 分钟后主动中止，退出 1；未进入编译，未得到测试结果。复现直接运行上述命令。
- 当前共享 `target/release/me-editor.exe` SHA-256 `7e0ee6fd3e806d531f0b51e12b3652312ee283711e8a9c7b73efcbacb46a4bb0`，Player 为 `7d3b68d4e39b96acaf6907e9132c54a9438743b1a0d969249a10bac99f196fd3`，均不同于旧基线指纹；旧 Editor 禁用态对应真值尚未修正或复跑。此前 `tmp/docs-artifacts/sprite-swap-legacy-disabled-bin/` 的六 ROI 零差异是旧 Player 结果，不能替代 Editor 回放通过。
- 仍需补充 SS-02～05 的可执行五态、故障及恢复、重打包、遮罩／Alpha Hit、Camera／World 和 Inspector 事务样本及逐步独立引用／事件／RGBA 真值；SS-04 入口尚未合入，`python -B scripts/ss04_preflight.py` 在 `5ec302b` 退出 1，`inspector_entry_tracked: FAIL`。当前无冻结双端候选，不得标记完整验收通过。原始已有证据路径见前文；本轮未生成运行抓帧。

## 五态源真值静态核对

- `scripts/check-sprite-swap-source-truth.py` 独立固定 Button、Toggle Off、Toggle On 各五态的切片编号及源 RGBA，核对场景槽位、图集条目、导入矩形和每个切片的全部源像素。`python -B scripts/check-sprite-swap-source-truth.py` 退出 0，15 项通过。
- 场景目标图使用作者颜色和圆角，源 RGBA 不是屏幕 ROI 真值。此检查不覆盖回放步、交互事件或渲染结果；五态逐步真值和 §7 的专项场景仍须完成，不能据此交付完整候选验收。
- 重试 `cargo test -q -p me-ui-bridge --lib ss03_ --message-format=short` 时显示受管构建队列等待；会话中断后进程句柄已失效，未取得退出码或测试结果。不得记为通过。

## 旧版逐步事件真值接入

- `scripts/capture-canvas-sprite-swap-states.py` 新增 0–13 步的累计事件断言，固定步骤 3 的 Button 点击、7/8 的 Mute 开关、11 的互斥组 Low/High 事件及其顺序；其余步骤要求不增加事件。期望来自变更前旧版 14 步回执，不从本次候选帧回填。
- Python AST 读取脚本中的 `EVENT_TRUTH` 并对照 `tmp/docs-artifacts/sprite-swap-legacy/legacy-comparison.json` 全部 14 个历史前缀：退出 0，`PASS: 14 legacy event prefixes`；`python -B -m py_compile scripts/capture-canvas-sprite-swap-states.py` 退出 0。命令示例：`python -B -c "import ast,json; from pathlib import Path; m=ast.parse(Path('scripts/capture-canvas-sprite-swap-states.py').read_text()); d=ast.literal_eval(next(n.value for n in m.body if isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id=='EVENT_TRUTH' for t in n.targets))); rows=json.loads(Path('tmp/docs-artifacts/sprite-swap-legacy/legacy-comparison.json').read_text()); assert len(rows)==14 and all(r['logs']==[v for k,vs in d.items() if k<=r['step'] for v in vs] for r in rows)"`。
- 此次未运行候选 Player；14 步只提供事件真值，不构成五态覆盖、实际引用或独立渲染 ROI 真值。禁用态、回退与恢复、图集重打包、遮罩／Alpha Hit、Inspector 事务及 Camera／World 仍待补齐，整体验收未通过。

## 统一验收结论

按 `docs/designs/canvas-standard-controls.md` §6.1、§7.1–§7.4 复核。被测主线输入为 `d39cf4b`，已包含 Inspector `71e7566` 和专项回放 `d8c9340`。以下是夹具预检及可复用证据。正式共享 Release 验收由 `task_6f6a3e21` 用同一冻结候选执行。

| 用例 | 本次结论 | 步骤和期望来源 |
| --- | --- | --- |
| SS-01 | Editor／Player 定向预检通过。原版 Editor 禁用态复跑缺少原指纹产物。 | `scripts/canvas-sprite-swap-legacy-truth.json` 固定 0–13 步、Off／On 禁用初始帧、原回调及三个 ROI 的 RGBA SHA-256。普通旧 RON、原冻结 MSCENE52 BIN、两个派生 RON 和对应冻结 BIN 共 32 个检查点。真值转录自变更前 Player 的两份 SHA-256 已核对报告。 |
| SS-02 | Debug 定向预检通过。 | `scripts/verify-canvas-sprite-swap.py` 的 `track_steps`、`truth`、`callbacks` 和 `rois` 固定 42 步输入、状态、切片 ID、GUID、路径、事件顺序及输出 RGBA。覆盖 Button 五态、Toggle Off／On 各五态、优先级、捕获取消、键盘／手柄、组仲裁和勾选图显隐。 |
| SS-03 | Debug 专项预检通过。缺图恢复使用同一作者场景重载，进程内资源恢复另有解析探针。 | `fallback` 验证坏 GUID、失效切片、On 同态回退及无目标；`recovery-missing`／`recovery-ready` 验证恢复；`matrix`／`repack` 比较 Cook 后图集页、代际及 UV，遮罩和 Alpha Hit 由 `mask-*` 步验证。原子解析探针保留在 `crates/me-ui-bridge/src/ss03_reference_tests.rs`。 |
| SS-04 | Release Editor 定向复跑通过。 | `crates/me-editor/src/headless_canvas/sprite_swap.rs` 固定预览切片、回退文案、缩略图、事务、回调及 RON／BIN 往返。消费脚本要求退出 0 且写出成功回执。 |
| SS-05 | Debug 双端对账通过。正式 Release 待批次验收。 | `matrix` 为 Overlay，`camera`、`world` 各两步，分别验证红色有效槽和白色作者图回退。 |

### 复现与产物

在任务工作树执行，`$bins` 指向同批冻结候选目录且三个可执行文件指纹与候选清单一致。首条命令产出 SS-02／03／05，次条命令产出 SS-01／04。每次使用新输出目录。

```powershell
crew-build -- python -B scripts/verify-canvas-sprite-swap.py --editor "$bins/me-editor.exe" --player "$bins/me-player.exe" --cli "$bins/me-cli.exe" --output tmp/docs-artifacts/task_6f6a3e21/sprite-swap-matrix
python -B scripts/verify-canvas-sprite-swap-baselines.py --editor "$bins/me-editor.exe" --player "$bins/me-player.exe" --output tmp/docs-artifacts/task_6f6a3e21/sprite-swap-baselines
```

- 专项命令使用 `task_3cf381fb` 的 `3c284ef` 冻结 Debug 取证程序，Player 文件名为 `me-player-report.exe`。退出 0。7 个子场景共 55 步、359 组双端 ROI、304 次固定真值比较，差异像素与最大通道差均为 0。Vulkan／AMD Radeon RX 6800 XT，320×180，5 次 Cook、7 次 Editor、7 次 Player 均退出 0。报告 `tmp/docs-artifacts/task_62cf03c6/debug-preflight/report.json` SHA-256 `d265cb585d324c3fc0a10cb50d91ceed70043028fdd185f1c31e36fc0dd36ae8`。逐步报告保留期望引用、实际提取、累计回调和 ROI。Editor SHA-256 `1fb13f9653da3ec842428b0373486f300278b31742366a730653bf7ad29f3032`，Player `2b7c574b107f43a944fbeaa8d6219cd40592f4219587fbb21ce578bd29f1091e`，CLI `6aad22a375db89234cf266d3441891af1a2ab8a53f312f2b6532094d2ef00e82`。
- SS-01 用同一个 Debug Player 和 `--case legacy-player` 退出 0。1280×720、6 条命令全部退出 0，32 个检查点、96 个 ROI 与历史真值 SHA-256 一致，回调顺序一致。报告 `tmp/docs-artifacts/task_62cf03c6/legacy-player-final/report.json` SHA-256 `1d518bd7574521a6ebd369d2ef0e1cd06fee4aaa3f648998fe0a317da32ea629`。
- SS-04 使用冻结 `f7377eb` Release Editor，SHA-256 `cfae1035ae930cb0bdeb695a0b55c5ae7f789e01c4e5fad819a40836a36f69ac`，用 `--case inspector` 退出 0。成功回执记录 5 个 Button 状态、10 个 Toggle 组合及准确 200 px 栏宽。报告 `tmp/docs-artifacts/task_62cf03c6/ss04-final/report.json` SHA-256 `dc70d446590746141e0cd47d0d424bae8b114af1579d589d4cd88b902de98962`。
- `cargo build -p me-editor --message-format=short` 退出 0，复用共享 Debug 缓存。Editor SHA-256 `a3a6d2bdc3fae60bba43ce33903c1364c85fe2f89be8de6f3f46b95a42b2f909`。按上文基线命令将该 Editor 与 `3c284ef` Debug Player 配对定向复跑，退出 0。SS-01 的 12 条宿主命令全部退出 0，32 个双端检查点、96 组双端 ROI 零差异。两端各自的 96 个 ROI 与历史哈希相同，SS-04 回执通过。报告 `tmp/docs-artifacts/task_62cf03c6/baselines-current-final/report.json` SHA-256 `2abb11a2cbea84385c129825d54e3a0656a58152ed667536b869a790561f806e`。
- `python -B scripts/ss04_preflight.py` 退出 0。场景当前版本 55 与魔数一致，文件保留版本 54 读入分支。早期子单的“Inspector 入口缺失”已由源码与实测消项。旧取证 Editor 调 Inspector 命令曾空退出 0，脚本现在必须见到回执文件及五态、十组合和栏宽字段才通过。
- SS-03 早期阳性对照失败涉及未确认版本的共享 Player，归为证据缺口。相同风险点用固定指纹版专项复跑补证。`cargo test -q -p me-ui-bridge --lib ss03_ --message-format=short` 退出 0，2 项通过，覆盖同一个解析实例中的资源可用性变化、作者图回退和无效目标。双端渲染夹具覆盖重载后的资源恢复。

### 未关闭项与优先级

- P2 旧 Editor 证据缺口。旧 Editor 禁用 Off／On 的历史退出码均为 101，见本记录前段。已核查共享 Release 归档和共享 Release 目标目录，未发现 SHA-256 `0dd766d04bf054572b8f12bf3bf279f6d73f6463e8b904149699b3ac0d95d70c` 的旧 Editor。旧版对账的精确 RGBA 已由旧 Player 冻结，本轮复现仍以该独立真值为准。候选 Editor 的专用回放使用这套禁用态真值，源码新增 `--canvas-sprite-swap-size 1280 720`，避免误用标准控件的启用态断言。
- P1 发布批次门禁。正式共享 Release 单仍须对 SS-01～05 使用同一冻结候选运行上述两条命令，保留候选提交、二进制 SHA-256、退出码、每步实际引用、逐 RGBA 差异及原始产物路径。宽屏旧版三个 ROI 固定为左上含、右下不含。
