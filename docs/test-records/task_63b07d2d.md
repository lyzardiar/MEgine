# task_63b07d2d · 2D 浮力效应器走查

## 判定

Windows x86_64 MSVC Release 冻结候选 `f24768fc8eaec8c7795f2d241e1a3c6a5a11c1c2`。二进制源码 `1983f9c511d476c737cb3362906ed60a6c19dfd6`，默认 features。BE2-U01～06 的内置断言全部通过，独立 Player 与 Editor 的 BE2-07 八步数值一致。Game 隔离通过。下表列出完整 UE 矩阵仍需补齐的断言。

| 用例 | 实测通过 | 覆盖缺口与整改位置 |
| --- | --- | --- |
| BE2-U01 | 300、280、200 逻辑 px 的字段矩形与断点通过。正反 Tab、折叠跳过字段、键盘移除路径、Layer 31 滚入视区通过。Cancel 回焦且零事务，Apply 回焦且只增一笔，掩码为 `0x80000000`。 | `crates/me-editor/src/physics_2d/buoyancy_effector/verification.rs` 的 `layout_and_keyboard` 在 200 px 注入 `GameViewportMetrics.dpi_scale=1.5`，仍检查逻辑矩形。补 Editor 物理像素缩放、标题与状态换行、滚动焦点边框的离屏绘制断言。 |
| BE2-U02 | 两个添加入口命中，默认六字段正确，焦点落在折叠按钮，重复项不可点击。缺变换、断层级、父级停用、非有限值、刚体限制及三种无作用状态的文案和高度通过。启用 Fixed、仅线阻尼及可选 Collider 开关下显示 `Liquid configured`。 | 同文件的 `add_and_feedback` 应逐状态断言辅助线颜色、线型、隐藏、复选框值和修复提示，并覆盖重复添加提示及修复刚体后字段保留。 |
| BE2-U03 | 父级镜像与旋转下 `Surface Y=1.5 m`。两档缩放和平移的端点最大误差约 0.000016 逻辑 px。两条 6 px 刻线指向世界 −Y 的投影，短段仅一条中点刻线。圆和旋转盒测试有独立 Collider 图元。出视口时线为 0，高度保持。典型离屏帧可见水平线和两条下刻线。 | 已检查就绪线 UI 树色值 `#38BDF8`、宽 2 逻辑 px 且指针穿透。投影断言及图元证据见 `crates/me-editor/src/headless_buoyancy_effector_2d.rs` 的 `projection`。 |
| BE2-U04 | 添加、四个数值、层掩码、关闭、移除，共 8 笔。逐步 Undo／Redo 的数据快照通过。Esc、非法输入、无变化 Apply 零笔。三项负值从正值归零各一笔，重复负值及负零零笔。偏移草稿和提交的高度读数分别为 0 和 −0.5 m。 | `verification.rs` 的 `author_transactions` 应在 Undo／Redo 每一步补采焦点、状态、液面线型和下一绘制帧位置。 |
| BE2-U05 | 折叠保留 1 条线。空选、隐藏、关 Gizmos、Scene 3D、停靠及最大化 Game 均为 0 条，返回 Scene 2D 为 1 条。Play／Pause／Step 高度依次 0.5／0.75／1.0 m，图元跟随。偏移编辑入口只读，Stop 恢复 0 m、脏标记和历史。停靠 Game 与独立 Player 抓帧均无液面线。 | `headless_buoyancy_effector_2d.rs` 的 `visibility` 应补每个运行态的字段与组件菜单只读断言，并逐态报告 Collider 图元。当前选择模型为单选，缺多选操作入口，未执行该子项。 |
| BE2-U06 | ID 41 的启用和关闭档重开时均保留六字段，高度 0 m，分别有 1 条实线图元和 64 段虚线图元。移除及旧档无组件卡、无线。四档重开均未标脏，旧档 SHA-256 前后一致。Prefab 关闭覆盖重开为 64 段，还原继承重开为 1 条。 | `headless_buoyancy_effector_2d.rs` 的 `save_reopen` 应补重开后状态文案断言。生产 Cook 沿用共享 QA 的 `d7b2d47` 归档，本次用该已 Cook 输入复跑冻结 Player。 |

## 复现命令与退出码

在任务工作树仓库根目录执行。候选指纹、回放结果、抓帧和日志均取自本次验证。辅助比较脚本保存在本地证据目录。

```powershell
$c = 'G:/work/github/MEgine/tmp/shared-release-candidates/f24768f'
$o = 'G:/work/github/MEgine/tmp/docs-artifacts/task_63b07d2d'
$p = 'G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/d7b2d47/cooked'
$s = 'assets/physics-2d-buoyancy/assets/scenes/Main.mscene.ron'
Get-FileHash $c/me-editor.exe,$c/me-player.exe,$c/me-cli.exe,$c/candidate.json
& $c/me-editor.exe --nographics --verify-buoyancy-effector-2d $o/editor.json --buoyancy-effector-project assets/physics-2d-buoyancy
& $c/me-editor.exe --capture-editor $o/scene.png --mscene $s --select Liquid --width 1600 --height 900 --dpi-scale 1.5
& $c/me-editor.exe --capture-editor $o/game.png --mscene $s --select Liquid --width 1600 --height 900 --dpi-scale 1.5 --game-tab
& $c/me-player.exe --nographics --verify-buoyancy-effector-2d $o/player.json --buoyancy-effector-project $p
& $c/me-player.exe --project $p --headless-capture $o/player.png --frames 0 --width 960 --height 540
python $o/compare.py
```

Editor 回放、两条 Editor 抓帧、Player 回放、Player 抓帧和最终比较均退出 0。Editor 7/7、Player 1/1。比较脚本的首次临时运行因 Python 采用系统编码读 JSON 退出 1，指定 UTF-8 后通过。BE2-07 双端报告只有场景路径不同。典型帧人工抽检使用 1024 px 缩图，原始帧像素比对在 Scene 内容区内找到 839 个液面颜色样本，Game 同区域及整个 Player 帧均为 0。

| 文件或输入 | SHA-256 |
| --- | --- |
| `candidate.json` | `aa66f585be3dfa224744e3df9df31623fbf43857d5f7d4b2c9e9a68ae8d33c32` |
| `me-editor.exe` | `e5c671e83967d66a7af52d48b32f62ae08932c9278811a3239a2d4b040f34913` |
| `me-player.exe` | `b8bf0e72128d35e5fb72b4be6301776272004f61801a1a2014c2115efe6bb76c` |
| `me-cli.exe` | `2610ff62cb5e8adfb2bb9f0a9b747ac08bae5f86d74e46b797b972bc3d8d710f` |
| 作者场景 | `cdee4c5d3879b22bb61bb85df83d5169d49ff2993d9c797fe7bf00fe9c79e669` |
| `d7b2d47` Cook 场景 BIN | `d158aabe0509f0534c24aa02109e8e7dc7be9a9548639dc2756769496f64788e` |
| `editor.json` | `573ea990f30a2ea9d0b0756022c999675da2f35bc154230599f8ce218a7e0264` |
| `player.json` | `d15a2c177c8af59a930ad7befc6eE4631bb154fd930cf5ebb8933a514a713e55` |
| `scene.png` | `e4c99696fd7a528854e695833780a65f210589bfe9aa282ebd3a4828a815ba47` |
| `game.png` | `1e3d5e8ade8c79331895e9846b032c4a39decd78d5c103527b011fcea2c5d242` |
| `player.png` | `6c0b060dd9e15ee621a3bf4dcB28ed5f69decfa58bc964a8322598fa9778aac2` |
| `compare.log` | `237ca2721cb01a71e6ee929934342aaf616b6b104e95386785a5f5fccc6ebf69` |

## 范围与待测

对照 `docs/designs/buoyancy-effector-2d-ue.md`、`docs/test-records/task_e6fb9c51.md`、上述无头回放源码和 `crates/me-editor/src/physics_2d/wireframe.rs`。此单仅提交走查记录。待测为表中的覆盖缺口，需扩展既有无头入口后重跑。无新增构建或全量回归。
