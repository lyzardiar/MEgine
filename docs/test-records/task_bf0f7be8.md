# task_bf0f7be8｜2D 区域效应器作者入口走查

## 候选与范围

按 [UE §5](../designs/area-effector-2d-ue.md#5-无头验收) 走查 AE2-U01～U07。冻结候选为 `f24768fc8eaec8c7795f2d241e1a3c6a5a11c1c2`，Windows x86_64 MSVC Release，默认 features。实算 SHA-256 与 [共享验证记录](task_e6fb9c51.md) 一致。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `aa66f585be3dfa224744e3df9df31623fbf43857d5f7d4b2c9e9a68ae8d33c32` |
| `me-editor.exe` | `e5c671e83967d66a7af52d48b32f62ae08932c9278811a3239a2d4b040f34913` |
| `me-player.exe` | `b8bf0e72128d35e5fb72b4be6301776272004f61801a1a2014c2115efe6bb76c` |
| `me-cli.exe` | `2610ff62cb5e8adfb2bb9f0a9b747ac08bae5f86d74e46b797b972bc3d8d710f` |

候选根为 `G:/work/github/MEgine/tmp/shared-release-candidates/f24768f/`，证据根为 `G:/work/github/MEgine/tmp/docs-artifacts/task_bf0f7be8/f24768f/`。冻结候选用于实际图像和 AF 回放，提交 `0c508289c8728029c2949092be377792dfdd0ea4` 用于无窗口 UI 树和键盘测试。两棵树在 Cargo.lock、区域夹具与 Editor／App／Physics／Scene／UI／UI Bridge／Render 源码范围内唯一差异为 Animator 回放文件 `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar/override_layer.rs`。

## 逐例判定

AE2-U01～U07 全部通过。

| 用例 | 观察与证据 |
| --- | --- |
| AE2-U01 | 冻结 Editor 在 870／1218／1305 × 900、DPI 1 抓取默认布局的 200／280／300 逻辑 px Inspector。宽度按默认 0.77 分割比及 4 px 分割条核算，帧为 `width-200.png`、`width-280.png` 和 `width-300.png`。窄栏缺区域缩略图可读字段、单位和折行诊断。精确控件矩形、全套正反 Tab、折叠跳过、Layer 31、Cancel 回焦零事务与 Apply 单事务由 `af04_layout_keyboard_and_mask` 覆盖。 |
| AE2-U02 | 缺失 Collider 帧可读 `No Collider 2D on this object` 和添加 Collider／开启 Trigger 提示，箭头区域无变化。缺失与关闭并存时无方向导引。实心、停用、无效形状及祖先停用在预期箭头位置均与缺 Collider 帧一致。关闭／零力／空掩码相对无组件档各有 92 个差异像素，灰色导引帧的视口彼此像素一致。九态优先级、复选框和配置保持由 `af04_status_priority` 与 `refreshes_force_and_sensor_state_with_history` 覆盖。 |
| AE2-U03 | 冻结 Editor `af04-authoring.json` 的添加与移除事务通过。两个入口、默认值、重复禁用、键盘移除后焦点、Collider／刚体与选择保留由 `af04_menu_transactions_validation_and_read_only` 覆盖。 |
| AE2-U04 | 冻结 Editor AF 回放恢复 Play 前 3 笔撤销、1 笔重做及脏标记。完整 6 笔键盘往返、无效或等价输入、Esc、无变化掩码 Apply、拖动释放及取消由 Inspector 定向测试覆盖。Scene 导引随撤销／重做刷新的线型及方向由 `refreshes_force_and_sensor_state_with_history` 覆盖。 |
| AE2-U05 | 冻结 Editor 的 Box 在 `90°` 朝上、`0°` 朝右。另对 `(3.5,5) / 120°` 和 `(3,2) / 300°` 两组变换，各用相机距离 20／40 抓启用及无组件对照。差分去除普通轮廓后，按 36 px 箭杆独立计算锚点到尖端五个采样点，最近实际像素中心最大误差 0.62 px。U 形帧保留凹口。精确箭杆、单箭和裁剪由 Scene 树测试覆盖。 |
| AE2-U06 | 停靠 Game 启用与无组件两档在视口采样区 `[300,140,1220,600)` 的 RGB 差异为 0，启用档区内有 5,112 个橙色目标像素。播放 Game 同区无青色辅助线。Scene 3D 启用档与无组件档在同区像素一致。独立 Player Box／Concave 仅有背景和目标色，分别含 6,006／6,084 个目标像素。折叠、取消选择、隐藏、关闭 Gizmos、最大化 Game 与 Play／Pause／Step 的姿态由 UI 树覆盖。 |
| AE2-U07 | 冻结 Editor 保存重开实测 `135° / 45 N / 层 2、31`，旧 RON 无效应器，打开及 6 步运行后 Stop 的 SHA-256 一致。启用、关闭、缺省三档及关闭 Prefab 实例覆盖保存重开由 `ae2_reopens_enabled_disabled_absent_and_closed_prefab_override` 覆盖，逐字段和线型对账。 |

## 复现与实际退出码

在本任务仓库根目录执行。下列路径以证据根为 `$o`、候选根为 `$c`。

```powershell
python "$o/run.py"
& "$c/me-editor.exe" --capture-editor "$o/scene-3d-absent.png" --mscene "$o/fixtures/absent.mscene.ron" --select 'Directional Sensor' --width 1600 --height 900 --dpi-scale 1 --scene-perspective
"scene-3d-absent exit=$LASTEXITCODE" | Set-Content "$o/scene-3d-absent.exit"
python "$o/audit.py"
python "$o/supplement.py"
python "$o/supplement-audit.py"
cargo test -q --locked -p me-editor --bin me-editor --message-format=short -- physics_2d::area_force::tests physics_2d::wireframe::area_tests composite_scene::tests --show-output
```

- 冻结候选 34 次抓帧和 2 次无头验证均退出 `0`。实参及退出码见 `commands.json`、`scene-3d-absent.exit` 和 `supplement-commands.json`。名为 `scene-play` 的通用抓帧进入 Play 后切到 Game，其像素不作为运行 Scene 投影证据。
- 两端 `--nographics --verify-physics-2d-area-force` 比较解析后的 `trace.json` 完全一致，30 条轨迹、159 步。作者报告 `verify-editor/af04-authoring.json` 为通过，SHA-256 `f507daffe6298506afe6dcb58721f2b84a06488dc40035d1a3fb0dd3ef95c5a3`。
- 两份像素审计退出 `0`。 `audit.json` SHA-256 `48402d28690b9fea99e6c25335205a0ca101869a3fa5da06ad47dbb59f352623`。 `supplement-audit.json` SHA-256 `62533ac65e2104b6ebf5f77dd4f3af313311bc025bc5cba26eef8aad384f5c76`。
- 无窗口 Editor 定向测试退出 `0`，13 项通过、0 项失败、436 项筛除。四组 UI 树的投影锚点、尖端和 36 逻辑 px 箭杆误差均小于 0.01 px。日志 `editor-source-tests.log` SHA-256 为 `6b8ce0e6b7578e17356303fb6eac010ac6233f8581153a3336d0c4ae6cd19034`，退出码见 `editor-source-tests.exit`。
- `git diff --cached --check` 与 `git diff --cached --name-status -- docs` 均退出 `0`，暂存文档仅本回执。
- 本次未重跑生产 Cook 和包内 BIN 启动，原有结果仍归属 `18fe4b2`。风险边界为冻结通用抓帧只验证当前画面，焦点、事务、最大化 Game 及 Play／Pause／Step 的序列依赖本次无窗口 UI 树测试。只提交本回执，原始截图、报告、日志和临时场景留在证据根。
