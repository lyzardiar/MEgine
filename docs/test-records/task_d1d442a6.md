# task_d1d442a6 · 3D CPU 粒子 Editor 作者链路与独立预览

## 合流与变更

- 作者事务 `40ffb34`、Scene 播控 `2429b6f`、Editor HDR `e105c70` 和无头验收 `d8a2769` 均在合流点 `8c0ddce` 的历史中。合流复测在 `crates/me-editor/src/main.rs` 补齐 3D Inspector 模块注册。
- `crates/me-editor/src/inspector_particle_3d*.rs` 和 `crates/me-scene/src/transaction/particle_3d.rs` 接入添加、移除、四组字段、Sprite 引用、撤销／重做与作者归档。连续拖动在松手时提交一次事务。
- `crates/me-editor/src/particle_preview*.rs`、`particle_preview_ui/layout.rs` 与 `controls/particle_input.rs` 负责 Scene 的单条播控、独立 4096 粒子池、2D／3D 切换、Scrub 请求替换和复位。全局 Play 从运行会话生成 Game 绘制帧。
- `crates/me-editor/src/compositor.rs`、`compositor/particles_3d_tests.rs` 和 `headless_frame_debugger.rs` 接入共享 HDR、Game 离屏捕获和相机提交数。
- `crates/me-editor/src/headless_particles_3d.rs` 及同名目录以正式输入和固定步驱动 P3D-04，记录 P3D-01／03 所需的 Game 定步状态、相机提交数、颜色和深度探针与 PNG。
- `assets/particles-3d/assets/scenes/DepthBlend.mscene.ron` 的透明层位见证使用内置单面 Quad。该像素只混合一层透明网格，符合原探针公式；实体 ID、投影范围和侧车 GUID 沿用既有值。

## 定向检查

```powershell
$proof = 'tmp/docs-artifacts/task_d1d442a6'
cargo run -q -p me-editor -- --nographics --verify-particles-3d "$proof/candidate"
```

- 候选运行退出 `0`。P3D-04 作者、播控、Scrub、布局、隔离五组全部通过，Game 六场景全部通过。适配器为 AMD Radeon RX 6800 XT，Vulkan，驱动 26.11.2。固定步为 1/60 秒，Game 为 384×256、`Rgba8UnormSrgb`。
- P3D-04 验证正式输入下的作者事务、RON 保存重开和二进制往返。F18000 请求被 F4 替换，重复 F2／F4 时各自的图像和出生序号一致。Scene 和 Inspector 各验证六档宽高，覆盖 200 像素窄栏、矮窗口、诊断和 Tab 顺序。双组件按 2D → 3D → 2D 切换，每次单条播控从 F0 待命后 Step 到 F1。全局 Play 从独立 Game 池推进到 F1、存活 2 粒，Stop 恢复作者态且 Edit Game 画面一致。
- Game 固定步和跨轮余数、WorldSpace 出生位姿与零值跳绘通过。三种广告牌相机在 F2 各提交 2 粒，27 个 UV／附加像素探针通过。DepthBlend F2 存活并提交 20 粒，16 个混合探针通过，透明网格在粒子之前，粒子测深且不写深度。F0 无粒子绘制事件，选定深度预览采样在 F0／F2 一致。
- 原始证据在 `tmp/docs-artifacts/task_d1d442a6/candidate/`，包含 6 份 Game 状态、5 份逐帧事件、12 张 Game／HDR PNG 和 2 张 Scene PNG。对应日志为 `editor-candidate.log`。

| 候选证据 | SHA-256 |
| --- | --- |
| `p3d-04.json` | `2f3fb47abb3cdceb063b8744fe164618287183168d051fff9442db1f99f47582` |
| `game-FixedStep.json` | `32a0ab12f647a2287c0557d6e1d5afb66943b14648734e726c50304583953221` |
| `game-DepthBlend.json` | `94de3fd58e26eb75ae09719cc29a2b8901504a5eef532c40218a00e3d22c7c4b` |
| `EditorAuthoring.mscene.bin` | `b17f0aa15389bf5b33c984a99db204189fd8c47614781814375f530060a9aaf3` |

### 先前运行与静态检查

- 合流首跑退出 `101`。`editor-first.log` 中的 `E0432／E0433` 指向缺失的 `inspector_particle_3d` crate 模块声明。SHA-256 为 `a9d173652a2e18f57887881c41ebae73139c386c16957c4226306329be6f1f4e`。
- 补齐注册后首次离屏运行退出 `1`，隔离探针在 Edit 中尝试读取仅由全局 Play 建立的运行资源。`editor-retest.log` 的 SHA-256 为 `f13e064d57ea30846746ef393891ec2daea241520c5e5fbdfe25b3540ba21b49`。
- 修正资源断言后，`editor-report/p3d-04.json` 记录 Editor 1/5、Game 5/6，退出 `1`，SHA-256 为 `8ed0c9e986a42bd71dd37bed8f69fb1d2398c73bf3443e3a1889a42e9d568654`。更正正式保存和全局 Stop 输入，让诊断经 Scene 帧准备刷新。Scrub 使用带速度的本地预览样本区分 F2 与 F4 画面。DepthBlend 原透明立方体两面各混合一次，因而换成单面 Quad。
- `editor-final.log` 记录共享构建产物路径缺失，退出 `101`，SHA-256 为 `d9fb9d6eeaa8980e89516b4a826f3ff39306c917f928e547f44c4e7dd8e87556`。受管队列重跑生成 `editor-final/p3d-04.json`，退出 `1`，Editor 4/5、Game 6/6，SHA-256 为 `347d04c3af3b02fd1e6ab7d0aff939f90ed3c74941618f9262c1e6337b9611a1`。隔离组已验证全局 Play／Stop，进入双组件步骤时按钮未露出，驱动改走 Inspector 滚动。
- `npm run check:asset-meta` 退出 `0`，检查器覆盖的 86 项资产均通过。另核对变更的 DepthBlend 场景和既有场景侧车均受 Git 跟踪。
- `python scripts/check-arch.py` 退出 `0`，25 个 crate，40 项软告警，详见 `check-arch.log`。

## 批次验证

- `task_7f6f6a1a` 使用同一冻结 Release 候选完成生产 Cook、作者归档回读、Editor／Player 定步和每相机提交数对账，以及 P3D-06 功能前基线逐像素比较。作者 Cook 回读命令为 `me-editor --nographics --verify-particles-3d <out> --cooked-authoring <package>`，其中 `<out>` 指向已生成作者场景的 Editor 证据目录。
- Game 的颜色探针源自 Frame Debugger 的 sRGB 预览，反解后记录线性 RGBA8。深度预览结合帧事件读写状态判断。原始 HDR 与深度精度由冻结候选的 P3D-03 独立对账覆盖。
