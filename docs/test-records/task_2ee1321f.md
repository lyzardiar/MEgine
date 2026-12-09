# task_2ee1321f Navigation 界面与 Scene 覆盖层复核

## 候选与范围

复用 QA 签收 `b6c74a34` 对应的 Windows x64 MSVC Release 默认特性候选 `b92cd5bde59582c1f841d37da39958a226a47222`。下文 `D` 指主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_58e54ca2/b92cd5b/`。按 `docs/designs/static-navmesh-3d-ue.md` §2～5 对照冻结源码、原帧、UI 树断言和回放报告。

- 清单 `tmp/shared-release-candidates/b92cd5b/candidate.json` SHA-256 为 `eeb93b9c42cac864e6369cb7e4d270105fead3375dd64a0f04858348b8d2152d`。
- 冻结 Editor SHA-256 为 `dbc26b11b004fa14e3aacd0a7d53e28d215f9ddbc525f93aeb9dd8b3a77fa380`。本轮用 `Get-FileHash` 复核清单和二进制，均与签收一致。原始 `D/editor.log` SHA-256 为 `69931dd97f5b50b623aa8e79e0da01333d20be287baca2ee5a424e44adccbc77`。

## 逐项判定

| 项目 | 判定与证据 |
| --- | --- |
| NVU-05 | **通过。** 两档 Scene 原帧 P1 均为 RGB `223,49,62`，红墙顶无蓝网。P6 均为 `122,153,189`，蓝红差 67。Game 开启 Gizmos 时 P6 为 `143,150,152`，两档对无覆盖参考的 RGB MAE 均为 0。抽检 Scene 与 Game 各一张，Scene 可见蓝网、墙周净空和绕墙路径，Game 无导航蓝网或路径。原帧见 `D/editor/{scene,game,game_reference}_{1280x720,1024x768}_f0.png`。Preview3D 及辅助视图通过描述符门禁，Game 描述符排除两个导航通道，见 `crates/me-editor/src/headless_nav3d/views.rs` 和 `crates/me-editor/src/frame_debugger_view.rs`。源与 Cook Player 各 92 条像素断言零失败，最大 MAE 0.000056，见 `D/check-pixels-{source,cooked}.log`。 |
| NVU-06 | **通过。** UI 结果卡与线段探针记录 N1 北绕 11.235 m、N2-A 南门 17.662 m、N3-A1 顺坡 7.543 m、N3-A2 西绕 24.563 m。冻结 `crates/me-render/src/nav_gizmo.rs::path_lines` 核对翠绿实线、菱形折点、终点环。见 `D/editor.log` 和 `D/editor/editor-{n1,n2-a,n3-a1,n3-a2}.ron`。 |
| NVU-07 | **结果卡目标岛字段失败，路径图元通过。** N2-B 封门、N3-B2 后院、N4-A 悬空岛均返回 Unreachable，具起点环、绯红阻断虚线和目标叉标。N3-B1 返回 InvalidTarget，目标搜索包络以目标为中心，半长 `[0.4,0.5,0.4] m`。见 `D/editor.log`、对应 `D/editor/editor-*.ron` 和 `nav_gizmo.rs::path_lines`。日志三个 Unreachable 结果卡均显示 `Target (Island —)`。在 `crates/me-editor/src/nav_panel.rs:85` 的 `NavPreviewResultCard` 补目标岛解析。严格模式保留零折点，结果卡使用合法目标投影的岛号。 |
| NVU-08 | **通过。** B1/B2 的可达段为琥珀实线，末端柱标位于 `(+9.4000,0,0)`，红虚线跨越 6.60 m 断口。结果卡分别显示 5.400 m、15.961 m。B2 保留北绕及 x≈7.2 m 进场折点。B1 F190、B2 F300 在 x≈9.3 m 零速，源与 Cook 对账一致。见 `D/editor.log`、`D/editor/editor-n4-b{1,2}.ron` 及 `D/compare-n4-b*-{source,cooked}.json`。柱标、实线和虚线依据图元探针与冻结绘制源码核对。 |
| NVU-09 | **状态反馈通过，Scene 提示布局失败。** 静态几何和烘焙参数变化触发陈旧，旧网格仍供查询。Bake 页与 Inspector 共用琥珀 `NavStatusBanner` 和 `Rebake Now`。保存重开、移动 Scene 相机和 Play→Stop 保持 Ready，重烘保留 sidecar 原字节。见 `D/editor.log` 和 `crates/me-editor/src/headless_nav3d/{authoring,replay}.rs`。灯光、动态刚体、代理编辑的零误报未在本批日志逐项复跑。冻结 `crates/me-editor/src/nav_panel.rs:118` 将 `NavSceneStaleBar` 单独放在右上角。按 §3.1 将 `Out of Date` 和 `NavSceneQuickRebakeBtn` 放到右下开关条左侧并复验窄视口。 |
| NVU-10 | **通过。** 缺件、热删、坏校验和、异版魔数四段各一条 WARN，GUID 保持不变。F90 热删后 F91 原位零速，同会话 Bake 后 F93 恢复移动。缺件 Cook 退出 3。见 `D/editor.log` 尾部 N5、`D/editor/editor-n5.ron` 与 `D/build-missing.{json,log}`。N5 RON SHA-256 为 `db1988bb53cefe2830d7dfcf0e0d66a2ea5e498c85205ef88d3b3b32edda7235`。 |
| NVU-12 | **现有盒模型与焦点断言通过，完整视觉验收证据有限。** `crates/me-editor/src/headless_nav3d/replay.rs:90` 对三页签运行 200×640 面板布局，断言交互按钮宽 ≥20 px、无横向越界、彼此不重叠。焦点断言覆盖 Q/W/E/R/T/F/Delete。冻结 `nav_panel.rs` 下三页签缩称、24 px 页签高度、少于 240 px 时 XYZ 三行及 `surface.rs` 下操作按钮单列符合规格。现有运行报告未量化 880×640 整窗下 Inspector、文本裁切与滚动可达性，也未断言 Backspace。补验入口为同一无头布局探针，可逐控件补测。 |

六态按共用 `crates/me-editor/src/nav_panel/surface.rs::status` 核查。Unassigned 灰色 Bake，Ready 绿标及 Rebake，StaleGeometry 琥珀提示及 Rebake Now，MissingAsset/CorruptNavMesh/UnsupportedVersion 红标及对应的保 GUID 恢复操作。动力学和状态以冻结报告为准。

Scene 可见性按冻结 `crates/me-editor/src/nav_actions/viewport.rs::visible` 核查。3D 且 Gizmos 开启时，激活 Navigation 或选中 Surface/Agent 任一条件可显示控制条及允许的覆盖层。两条件都不成立、切换 2D 或关闭 Scene Gizmos 时，两类导航描述符与控制条均被门禁挡住。`nav_actions.rs` 三个开关分别更新 Mesh、Islands、Agent & Path，Islands 仅改网格着色。此部分的选中、2D 和关闭 Gizmos 为代码级结论，现有冻结帧只覆盖开关处于正常显示时的 Scene 和开启 Gizmos 的 Game。

## 执行结果及复验

- 上游冻结 Editor `me-editor.exe --nographics --verify-static-navmesh-3d <独立输出目录>` 退出 0，记录见 `D/editor.json`。从 MEgine 仓库根启动，夹具使用候选源码版本。复现 NVU-07 在日志查询 `rg 'Target \(Island —\)' <editor.log>`。复现 NVU-09 布局偏差用 `git show b92cd5b:crates/me-editor/src/nav_panel.rs` 查 `NavSceneStaleBar` 的绝对位置。两项发程序修复后在新冻结候选复验。
- 本轮 Python Pillow 从原 PNG 独立复算两档 3×3 探针和 Game RGB MAE，退出 0。取样坐标按 `views.rs`，1280×720 为 P1 (640,347)、P6 (493,533)，1024×768 为 P1 (512,370)、P6 (355,569)。仅抽检 1280×720 的 Scene 和 Game，降采样为 1024×576 JPEG 后查看。本地衍生图位于隔离工作树 `tmp/docs-artifacts/task_2ee1321f/{scene,game}.jpg`，正式证据为 QA 原帧。
- 本轮复用冻结运行结果、独立复算像素并走查源码。没有新构建或运行宽范围批次。业务源文件未修改。

## 三项返工复核

`1d977e1` 的通过项及 `b92cd5b` 的两处偏差保留在上表。本节只更新 NVU-07 目标岛、NVU-09 Scene 提示位置及 NVU-12 整窗证据。

- `git ls-remote origin refs/heads/rewrite/v2` 退出 0，返回 `9856b7b341caeeccbd16edc70780c31affa990bf`。`git merge-base --is-ancestor c90ec36 9856b7b` 退出 0，确认交付线已含修复。
- 递归检查 `G:/work/github/MEgine/tmp/shared-release-candidates/` 中 7 份 `candidate.json`。取各清单的 `binary_source_commit`、`build_worktree_commit` 或 `commit`（按此优先级）执行 `git merge-base --is-ancestor c90ec36 <构建源码提交>`，均退出 1。该结果判定候选覆盖门槛未满足。`task_d77c1f64` 签收仍绑定 `b92cd5b`。

| 项目 | 修复单证据与同候选判定 |
| --- | --- |
| NVU-07 | `crates/me-editor/src/headless_nav3d/feedback.rs` 校验 N2-B、N3-B2、N4-A 的起终岛号和严格模式零折点。修复单定向回放记录分别为 #2→#1、#1→#0、#1→#2。同候选复验未执行。 |
| NVU-09 | `crates/me-editor/src/nav_panel.rs` 调整提示位置，`crates/me-editor/src/headless_nav3d/narrow.rs` 检查 372 px Scene 内提示和重烘按钮位于右下三个开关左侧，验证重烘命中及恢复 Ready。同候选复验未执行。 |
| NVU-12 | 同一 `narrow.rs` 探针覆盖 880×640 整窗的 200 px Navigation 三页签和 Inspector 导航组件，检查文字边界、滚动后命中、Backspace 清除选中内容与删除单字符。修复单回放记录为 68 个控件、139 个文本标签。同候选复验未执行。 |

修复单定向回放退出 0，记录见 `docs/test-records/task_18e4165a.md`，范围为 CPU UI 树与事件路由。共享验证需提供包含 `c90ec36` 的 Windows x86_64 MSVC Release／default Editor 清单与二进制 SHA-256。取得后，从匹配候选源码根目录执行以下定向无头命令，将实际退出码、日志指纹和三项判定回填本分片。

```powershell
& $frozenEditor --nographics --verify-static-navmesh-3d tmp/docs-artifacts/task_2ee1321f/nav-ui-recheck --nav-ui-only *> tmp/docs-artifacts/task_2ee1321f/nav-ui-recheck.log
$LASTEXITCODE
Get-FileHash tmp/docs-artifacts/task_2ee1321f/nav-ui-recheck.log -Algorithm SHA256
```

本轮执行 Git 与清单核验。新增抓帧 0 张，业务源码零改动。

## 3851378 共享 Release 返工签收

复用 `task_a7e31425` 的 Windows x64 MSVC Release / default 候选 `3851378f1623c75d52cd8a6b7d3da5b70777a00b`。上节的候选缺口是历史记录。既有判定继续绑定 `1d977e1` 与 `b92cd5b`，本节收口 NVU-07、09、12 的指定返工范围。

- `git merge-base --is-ancestor c90ec36 3851378` 与 `git merge-base --is-ancestor 7f3a96f1 3851378` 均退出 0。`git rev-parse '3851378^{tree}'` 返回 `04415a486b439dc922e0bfb37aacaedf3305509e`，与清单一致。
- 主工作区 `tmp/shared-release-candidates/3851378/candidate.json` SHA-256 为 `f1afeea552b58e3c6d18f51c9eeb9c91d35e59f7e3d7e8484aa44ac81e35dd62`。Editor SHA-256 为 `d4a151d0b4e568e874c077563dfbc184cf47676873762354e4b229fadcbb2f17`。
- 下表路径相对于主工作区 `tmp/docs-artifacts/task_a7e31425/3851378/`。`nav.log` SHA-256 为 `fe480ff55c06e0cc0df32ddcc5902bc98eba650fa96a9940a8355b1b94f77b94`。本轮用 `Get-FileHash` 核对清单、Editor、日志和三张原帧，用 `python -B -` 与 Pillow 完整解码三帧，均退出 0。三帧均为 880×640 RGBA。候选 `crates/me-editor/src/headless_nav3d/narrow.rs` 的布局探针断言 Scene 宽 372 px，日志记录三帧的实测矩形均为 `(304,177,372,439)` px。

| 项目 | 判定与原帧证据 |
| --- | --- |
| NVU-07 | **目标岛通过。** `feedback.rs` 与回放日志确认 N2-B #2→#1、N3-B2 #1→#0、N4-A #1→#2。三组结果卡显示对应目标岛，严格模式均不可达、零折点，红色阻断虚线探针通过。`nav/nvu-07-target-island.png` 完成解码和指纹核验，SHA-256 `179939e5070d887e5f482d742ac41d604b87f86d86a77470287a5b92c2537940`。 |
| NVU-09 | **提示位置通过。** 抽检画面确认琥珀色 Out of Date 与 Rebake 同处 Scene 右下控制条，并位于 Mesh、Islands、Path 左侧。回放确认点击命中，重烘恢复 Ready 与四岛，GUID 及 sidecar 字节不变。`nav/nvu-09-stale-scene.png` SHA-256 `60874fa54f576ad20092f0a34a1893d10b67f1dcc858eb66434a76ab4c59474d`。 |
| NVU-12 | **200 px 整窗文字、滚动与 Backspace 通过。** 三页签和 Inspector 的 Surface、Agent 组件合计检查 68 个控件与 140 个文本标签。布局与事件探针校验文字边界、控件尺寸、滚动后可见及命中。抽检 Preview 可见页签、单列操作与 XYZ 三行，Start X 保持焦点并显示 `-45.800`。回放记录滚动 33 px 后命中 Start X，隔离 Q/W/E/R/T/F/Delete/Backspace，且 Backspace 先清空选区，再将 `-45.8000` 删为 `-45.800`。`nav/nvu-12-narrow-panel.png` SHA-256 `f9d095c994a50a465a2708760b9e4d317d2768b134c2106151f9b561db2f141d`。 |

上游在候选源码根目录执行下列命令，构建和 Vulkan 无头回放均退出 0。复跑时使用独立输出目录。

```powershell
$r = 'G:/work/github/MEgine'
& "$r/tmp/shared-release-candidates/3851378/me-editor.exe" --nographics --verify-static-navmesh-3d tmp/docs-artifacts/task_2ee1321f/nav-ui-recheck --nav-ui-only --nav-ui-frames
$LASTEXITCODE
```

本轮抽检 NVU-09、12 各一张降采样 JPEG，衍生图位于隔离工作树 `tmp/docs-artifacts/task_2ee1321f/3851378/`。复用共享回放，无新增构建或批次运行。三项指定返工均已核验，原表记录的历史覆盖范围仍适用于对应候选。
