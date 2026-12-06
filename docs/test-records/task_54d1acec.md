# task_54d1acec｜2D 折线 05a／05b 共享 Release 复验

05a、05b 和 Scene 覆盖层隔离复验通过。供 task_924108f5 继续视觉复审的 1440×1080 Scene 原帧已就绪。

## 候选与范围

- 项目主干 `origin/rewrite/v2` 与本单检出的集成 SHA 均为 `994810d859b4bd69dd40889aed4be7f92f2c4264`。集成树为 `c561a1dfaa294a869c59976c7a0a7421576daed6`，包含修复 `6194594e733cf3acd3bc447efc468cfe2ad6f171`。`origin/main` 指向仅有初始提交的 `35136de`。主工作区当前分支、其上游和本单检出均确认了实际集成基线。
- 现有 `1635c51` 锁文件指纹不同，`10e6bc7` 与集成树之间有两处 me-scene 开放边缘归档探针源码差异。构建前不存在匹配的 `994810d` 冻结清单。使用共享 `target/` 经受管队列一次编译 Windows x64 MSVC Release，默认 features，locked、offline。Cargo 编译用时 9 分 53 秒。
- 依据 [折线 UE 05a、05b](../designs/line-renderer-2d-ue.md#scene-折点与状态图例)，核对 `crates/me-editor/src/inspector_line_renderer_2d/{scene,replay}.rs`、`crates/me-editor/src/viewport_tabs.rs`、`crates/me-editor/src/headless_line_renderer_2d.rs` 与 Player 折线运行探针。提交范围为本分片记录。

以下产物路径均相对于主工作区 `G:/work/github/MEgine`。

| 冻结产物 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/994810d/candidate.json` | `6b1cca5fe3fbae915c809fd424d8e5cfdbc690da0953257778315f06cec7f054` |
| `tmp/shared-release-candidates/994810d/me-editor.exe` | `6aafe727bffc5825690dd7aea98273cd71d417b656638dc523719f459c817c85` |
| `tmp/shared-release-candidates/994810d/me-player.exe` | `ba4e2df1daf99316b7de2c3067ffce59d2cc2e5c20aeb26a0a3fd5003274d828` |
| 构建输入 `Cargo.lock` | `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e` |

## 复现与退出码

从本单源码根目录执行。冻结脚本先核对源码和候选配置，有匹配清单时直接校验指纹并复用。实际 Cargo 命令为 `cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_54d1acec'
crew-build -- python -B "$out/freeze-release.py"
python -B "$out/run.py" editor
python -B "$out/run.py" player
python -B "$out/probe.py"
python -B "$out/compare.py"
python -B "$out/compare-baseline.py"
```

实际 Editor／Player 回放并行，两个入口均由 `run.py` 调用冻结二进制，参数为 `--nographics --verify-line-renderer-2d <证据目录>/<editor|player>`。六个命令均退出 0，对应同名日志和退出码文件位于证据目录。Editor 65 个状态通过，其中 Scene 30 个，Player 35 个状态通过。折线纹理及归档仍沿用 `02e4d92` 已覆盖的 LR-01～07 基线，当前回放自带的运行状态作为隔离对照。基线对账位于 `tmp/docs-artifacts/task_4ec9bd36/retest-02e4d92/pixel-comparison.json`。

## 逐项结果

| 检查 | 实测 |
| --- | --- |
| 05a 双向选中 | Scene 点选 `#1`，Inspector 反选 `#2`，两处同步。双向操作点序均为 `[A,B,C]`，撤销深度 0、重做深度 0，场景未变脏。普通点 `#0`、`#2` 原帧亮色字形像素分别为 22、21。 |
| 05a 拥挤优先级 | 六点重合显示四个互不重叠的编号 `#0/#1/#2/#5`，选中的 `#5` 占据优先位置。选中操作撤销深度 0，场景未变脏。 |
| 05b 红线提示 | 目标 AB 两侧、空心菱形四边和加号四臂均命中像素探针，BC 无提示高亮，菱形内部可见红线。浅黄／深色衬线 13.09:1，红底／深色衬线 4.69:1，浅黄／红底直接对比 2.79:1。两条实际衬线边界符合沿用的 3:1 判据。 |
| 05b 提示撤下和插入 | Shift 优先命中点、移出范围、松开 Shift 均撤下提示，点序和事务保持。Shift 单击后为 `[A,(-1.9999998807907104,0),B,C]`，新点选中为 `#1`，B、C 显示 `#2/#3`，撤销深度增加 1，重做深度 0。 |
| Game 隔离 | 源码中折线作者覆盖层唯一绘制入口挂在 Scene 视口。Editor Game 离屏渲染经独立 Game 捕获路径，Player 使用运行态路径。当前 Editor Game／Player 35 对全帧 RGBA 最大通道差为 0，两端各自对比 `02e4d92` 也是 35 帧零差异。Scene 交互帧与 Game 对照帧来自各自的回放。 |

本次验收失败用例 0。构建有 7 条未使用代码／变量警告，Editor 有宿主 Windows 字体 `mstmc.ttf` 载入警告，两端回放与像素探针均通过。本单无剩余待测项，task_924108f5 继续负责下游视觉复审。

## 原帧与证据

原始报告与日志位于 `tmp/docs-artifacts/task_54d1acec/`。已抽检拥挤与插入提示两态的降采样预览，下表列出 `editor/authoring/` 内供下游消费的原帧。

| 证据 | SHA-256 |
| --- | --- |
| `05a-scene_select.png` | `c5d3f4623f99fdd9dd2dedea0b75883f058e25e7eb97e67c783f186d6d659d4d` |
| `05a-inspector_select.png` | `011bb5e4fa060678d7a534f6f1d6bda7ece442a1ad5649504f2b0835a8be9129` |
| `05a-crowded_selected_priority.png` | `f58341ad41093f978ed8ec04a22962345c052f085caa41c1cdf5444e84840bcd` |
| `05b-insert_hint.png` | `5f759c1fdc0e5281eb500562839180ca0a8662d58319f0170935e53ae0c7b0a5` |
| `05b-inserted.png` | `4780ebf4055f61f227d7ab184b5f5dc36eeb1ac0363264f59bc412a342d06862` |
| `editor/report.json` | `db4ebc1fac8c728febeb1535762725c6f6e50f03a261cb03222fea4ef615e5f8` |
| `player/report.json` | `9454a2f773cf436e3b15f7742f2cdc3f3512f35afe47c4a799e6a82fbcc97e76` |
| `pixel-comparison.json` | `2f6e811a56194a17d5d133f29c561861cc5174c67de28c531763f26950a96ea6` |
