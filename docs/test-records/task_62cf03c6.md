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
