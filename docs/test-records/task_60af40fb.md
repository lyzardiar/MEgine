# task_60af40fb 静态 3D Navigation Editor 验证

## 改动范围

- `crates/me-editor/src/nav_panel.rs`、`nav_panel/`、`nav_actions.rs`、`nav_actions/` 与 `inspector_nav.rs` 接入 Navigation 菜单、Bake／Object／Path Preview、Scene 入口及代理 Inspector。参数和绑定编辑通过场景事务提交，重烘保留已有绑定 GUID。
- `crates/me-editor/src/viewport_scene.rs`、`frame_debugger_view.rs` 和 `crates/me-render/src/{nav_gizmo,overlay}.rs` 接入 Scene 3D 深度测试覆盖层及网格缓冲缓存。Game、Preview3D 和辅助 RenderTexture 的描述生成路径均过滤导航覆盖层。
- `crates/me-scene/src/navigation/geometry.rs` 共享烘焙、Geometry 诊断和拾取的静态源筛选。
- `crates/me-editor/src/headless_nav3d.rs` 与 `headless_nav3d/` 提供夹具烘焙和离屏回放。夹具 Surface 绑定沿用 GUID `5db822d24d13448e9b0cc92d58a0071f`，回放工程及产物写入 `tmp/docs-artifacts/task_60af40fb/`。

## 快速检查

| 命令或检查 | 实测结果 |
| --- | --- |
| Debug 离屏夹具烘焙 | 退出 0，390 个多边形、3 个岛，归档 61,412 字节。SHA-256 `3effec313cca150584a6889881878341d22f8b5e97af4226d7e06556ce20782f`。首轮主线程栈溢出已通过独立工作线程修复。 |
| `npm.cmd run check:asset-meta` | 退出 0，142 项资产，缺失、未跟踪及错误均为 0。 |
| `python scripts/check-arch.py` | 退出 0，26 个 crate，46 条软警告。 |
| `git diff --cached --check` | 退出 0。 |
| Debug Editor CPU 回放 | 首轮退出 1，200 px 栏内 `NavField_AgentRadius` 实测 14 px。改用 `UiTree::set_style` 后，200 px 几何、焦点屏蔽、单笔 Undo/Redo 和 2048 拦截通过。第二轮退出 1，N2-A 实测 `17.817062 m`，规格 `17.662385 m`。N1 实测 `11.235487 m`。N3 查询状态依次为 `Complete / Complete / InvalidTarget / Unreachable`，N4 为 `Unreachable / Partial`。 |
| Debug CPU 分段回放 | N2-A 额外途经 `(-16.2, 0, -2.2)`，南门通行，精确长度未达规格。N1 在 F183 到达 `(3.934149, 0, -0.075258)`，Stop 还原位姿和 dirty 标记。N4 部分路径停在 `X=9.299999 m`，速度为 0。F91 热删当步急停通过。 |
| 隔离工程重复烘焙 | 退出 0。二进制与 `.meta` 的 SHA-256 均逐字节一致。 |
| 合并 `ba47efd` 后 Debug GPU 回放 | 退出 1，仅 N2-A 精确弧长、P6 基准地面灰度失败。GPU 为 Radeon RX 6800 XT，Vulkan。 |
| `git merge-tree --write-tree origin/rewrite/v2 HEAD` | 修复与 Sprite IK 的菜单冲突后，`3346dac` 对 `ba47efd` 合入预检退出 0。 |

合并后 Editor 回放通过的断言包括六种 Bake 状态横幅、Shift／Ctrl 场景拾取及预览状态、N2-B 封门与保 GUID 重烘、N3 坡面和矮梁查询、N4 部分路径、N1 双分辨率代理色点和 Play／Pause／Step／Stop、N5 热删 F91 急停及缺件／校验损坏／异版的原位恢复。Object 离屏断言覆盖失活源，完整 `F-01..F-14` 归入后续批次。

`1280×720` 和 `1024×768` 采样一致。P1 Scene 红墙 `[223,49,62]`，P6 Scene 蓝网 `[122,153,195]`。P6 Game 和关闭覆盖层的参考均为 `[143,150,163]`，逐图 MAE 为 `0.000000`。参考地面 `|B-R|=20`，规格上限为 12。Game（Gizmos 开启）、Preview3D 和辅助 RenderTexture 的导航描述隔离断言通过。N2-A 弧长偏差 `+0.154677 m`，P6 灰度偏差 `+8`，两项均保持严格失败。

## 回放和批次范围

复现入口在仓库根目录执行。共享 Release 的 Player／Cook 回归及视觉复核由后续验收使用同一候选完成。

```powershell
cargo run -q -p me-editor -- --nographics --bake-static-navmesh-3d-fixture .
cargo run -q -p me-editor -- --nographics --verify-static-navmesh-3d tmp/docs-artifacts/task_60af40fb
```

`--verify-static-navmesh-3d` 支持附加 `--nav-cpu-only`，用于单独复现事务、查询和 Play 回放。

离屏产物位于 `tmp/docs-artifacts/task_60af40fb/`，包括 `project/`、`editor-nav-state.txt` 和双分辨率帧图。后续批次验证共享 Release 上的 Cook 缺件退出 3、Player 轨迹与图像对账、完整 Object 诊断矩阵和覆盖层视觉样式。

## 制作人复审补充

前版 `dc8542c` 的验收结果见上文。复跑前确认 `dc8542c` 对远端 `rewrite/v2` 的 `02e4d92` 合入预检退出 0。

- `crates/me-nav/src/{query,flat_path}.rs` 保留门户中点 A*。N2-A 的首条门户位于 `X=-16.2`，在 `Z=-2.2` 收口，漏斗因该走廊的内部划分多走一个拐点。等高路径现在沿实际共享门户连续验证直线，可省去该拐点及门口的共线点。跨高程路径继续按三维漏斗保留坡面折点。
- `crates/me-nav/tests/workstations.rs` 与 `crates/me-editor/src/headless_nav3d/replay.rs` 校验 N2-A 六个折点、北缝不可投影、南门跨墙段 `Z=3.8 m`、N2-B 封门后的岛数和空路径。Editor 回放核对 N1 及 N3 坡脚、坡顶、坡中高度、西绕距离和矮梁阻断。
- `assets/static-navmesh-3d/NavObstacleCourse.mscene.ron` 仅将主地面 PBR 蓝通道由 `0.34` 调为 `0.28`。`docs/designs/static-navmesh-3d.md` 同步材质和等高路径规则。`crates/me-editor/src/headless_nav3d/views.rs` 输出两种分辨率的关闭覆盖层图 `game_reference_*_f0.png`，并在同一回执列出 Scene、Game 和参考读数。

`cargo test -q -p me-nav` 退出 0，24 项通过。暂存区资产配对检查退出 0，共 142 项，缺失、未跟踪和错误均为 0。架构门禁退出 0，共 26 个 crate、46 条软警告。

| 定向回放 | 实测结果 |
| --- | --- |
| N1 | 北绕 `11.235487 m`。F90 位姿 `(-0.251078, 0, -3.600000)`。F183 到达 `(3.934149, 0, -0.075258)`，速度归零。 |
| N2-A | `Complete`，六点与规格一致，跨墙段 `Z=3.8 m`，北缝投影 `InvalidStart`。弧长 `17.662386 m`，距规格 `17.662385 m` 相差 `0.000001 m`。 |
| N2-B | 封门重烘得到 4 岛，`Unreachable`，0 折点。 |
| N3-A1/A2 | 均为 `Complete`。A1 坡脚 `(Y=0, Z=2.8)`、坡顶 `(Y=2, Z=-0.8)`，`Z=1` 插值得 `Y=1`。A2 避开陡坡向西绕行 `24.563431 m`。 |
| N3-B1/B2 | 矮梁下 `InvalidTarget`，北后院 `Unreachable`。 |

| 分辨率 | P6 Scene RGB | P6 Game RGB | P6 关闭覆盖层 RGB | 全图 MAE |
| --- | --- | --- | --- | --- |
| 1280×720 | [122, 153, 189] | [143, 150, 152] | [143, 150, 152] | 0.000000 |
| 1024×768 | [122, 153, 189] | [143, 150, 152] | [143, 150, 152] | 0.000000 |

首轮将蓝通道调到 `0.30`，Debug 回放退出 1，唯一失败为 P6 灰度差 13。调整到 `0.28` 后复用该轮编译的共享 Debug Editor，对最终夹具执行完整 `--nographics --verify-static-navmesh-3d tmp/docs-artifacts/task_60af40fb`，退出 0。P1 两档均为 `[223,49,62]`。P6 蓝网 `B-R=67`，Game 及参考灰度差为 9。Game 开启 Gizmos、Preview3D 与辅助 RenderTexture 的导航描述隔离通过。

三组对照图位于 `tmp/docs-artifacts/task_60af40fb/`，命名为 `scene_<分辨率>_f0.png`、`game_<分辨率>_f0.png` 和 `game_reference_<分辨率>_f0.png`。同分辨率 Game 与参考 PNG 字节一致，1280×720 的 SHA-256 为 `2ec699b52f99e210694ac5298431ee039b4517e6e952236a907096555b2ad1f8`，1024×768 为 `57a024960b5aa437c129b73dd631970b92e19e9ab098c74e11dfc180c29edc3d`。

最终夹具在隔离回放工程执行 `--nographics --bake-static-navmesh-3d-fixture tmp/docs-artifacts/task_60af40fb/project`，退出 0，390 个多边形、3 个岛。归档和侧车与已提交文件逐字节一致，侧车 SHA-256 为 `cc5f434056c932a1ac78b552614369e2385a8b0da435c0d9faba57303c650b2d`。Cook 工程和 Player 双端灰度、轨迹及 MAE 由 `task_58e54ca2` 共享候选批次验收。
