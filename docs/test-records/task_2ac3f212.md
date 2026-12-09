# task_2ac3f212 · RawImage Inspector 360／200 px 离屏走查

按 [RI-UE-01～03](../designs/canvas-raw-image-round3-ue.md) 验收。指定候选 `d3eace0` 的 RI-UE-01 未通过，两档 Texture Picker 都缩为 14 px，正常资产名不可读，200 px 的 Raycast Target 标签被截断。共享修复候选 `da694ab` 的 RI-UE-01～03 离屏断言全部通过，双档原帧确认上述问题已修复。本次提交验收记录。

## 候选与来源

两件 Editor 均为 Windows x86_64 MSVC Release、默认 features。实测指纹如下。目录根为 `G:/work/github/MEgine/tmp/shared-release-candidates/`。

| 冻结目录 | 源码提交 | Editor SHA-256 | candidate.json SHA-256 |
| --- | --- | --- | --- |
| `d3eace0` | `d3eace03257aa37a5fb7676635852658fc1b6959` | `2f8c0bec0476b2ff35314e344f3ddeead8fc0794a3697bf3621aaab3b04c9ada` | `bfed30f93968bdb998e1b867a03199c9da5145c9f792ad229c5c6f28b09fc520` |
| `da694ab` | `da694aba79b20f5ec077c9f65a0a23a7ddf1ec0b` | `5944b95424b7973e9126c171e73ce717aa20fa892aad95f6814a9941f0ada6c0` | `8942fa50a3767316f2b3265ceff07a8a4cedd565afd1364e19a7308759202d37` |

- RI-02 采用 `task_629eedce` 后续三路对拍，来源候选为 `d3eace0`。320×180／640×360 的局部 UV 四点、线性 Tint 和 None 白基底通过，合成 RGBA 为 `[71,137,99,255]`。回执 `task_629eedce/d3eace0/three-route-report.json` 实测 SHA-256 为 `d86256ba2a4db0475dfe871204324f17706b45799d49fa0c4962eebcb86e5790`。[RI-02 复现与路径](task_629eedce.md)
- RI-05 和 RI-07 采用 `task_8573031e` 的 `d3eace0` 原证据。RI-05 的 `bad-uv/summary.json` 实测 SHA-256 为 `b172b3b12e5b6a60a1a0df6cb00e3a157d38511cc8ea247d0231fc747fe900e8`。RI-07 的 `authoring/authoring.json` 与本次复跑字节一致，SHA-256 为 `fc9a47351797bc546e675659ddd2cc11eed6984dc5f1ca03264c92ec604eca6b`。[RI-05／07 复现与路径](task_8573031e.md)
- 修复版复跑 `ue.json` 与 `task_e8bf94d0/ue/ue.json` 字节一致，SHA-256 为 `d7030c768b6619a5e5cbdf2b6acc3d8fa9c0d947947d868626e9291acc55a928`，`failed_checks` 为空。[修复版 QA 回执](task_e8bf94d0.md)

## 两档判定

| 验收项 | 360 px | 200 px |
| --- | --- | --- |
| RI-UE-01 创建、布局与命中 | `d3eace0` 创建事务和 10 个中心命中通过，Picker 矩形为 `[758,288,14,24]`，资产名不可读，布局失败。 `da694ab` 通过，Picker 为 `[758,317,330,24]`，四组字段、资产名和操作标签可读。 | `d3eace0` 的 10 个中心命中通过，Picker 为 `[908,290,14,24]`，资产名不可读，Raycast Target 截断，布局失败。 `da694ab` 通过，Picker 为 `[908,319,184,24]`，Texture 独占一行，Locate 与 Clear 在下一行，UV 四项单列，Tint 与 Raycast Target 各占一行，底部可通过垂直滚动到达。 |
| RI-UE-01 键盘、边界与预览 | `da694ab` 的 10 个中心和 40 个边外 1 px 探针通过。正反 Tab 完整，折叠时跳过。连续编辑 UV 后 Game 改变 2368 像素，Scene 选框和八个手柄坐标稳定。 | 同一组 10 个中心、40 个边外探针、正反 Tab 和折叠断言通过。UV 提交值为 `[0.25,0.125,0.5,0.75]`，Game 改变 2368 像素，Scene 选框稳定。 |
| RI-UE-02 状态与重绑 | `da694ab` 的 None、局部 UV、Missing Texture、Unsupported Texture 与坏 UV 字段断言通过，作为宽栏对照。 | `da694ab` 通过。None 为 Tint 白基底，缺件与错误类型有棋盘。缺件长路径可换行读取，正常长引用可悬停或键盘聚焦读取完整路径。缺件时 Picker、Clear、Reset UV、Tint、Raycast 可达。重绑首个合成帧同时显示新资产名并恢复四个 Game 样点。 |
| RI-UE-03 事务与重开 | `d3eace0` 的 RI-07 通过 20 项作者断言。 `da694ab` 的 RON／BIN 重开布局和字段通过。 | `da694ab` 的 RON／BIN 各重开一次，两组均保留绑定 `assets/raw-image.png`、UV `[0,0,0.5,1]`、Tint `[1,1,1,1]` 和 Raycast 勾选。控件矩形位于内容区内，无横向滚动需求或重叠命中。 |

两档正向 Tab 均为 Picker → Locate → Clear → X → Y → W → H → Reset UV → Tint → Raycast Target，反向为逆序。 `d3eace0` 的回放覆盖 UV 组内 Tab。完整序列、边外探针、同帧回执和双宽重开结论由 `da694ab` 实测提供。

RI-05 的坏 UV 从 `[0,0,0,1]` 修为 `[0,0,0.5,1]`。 `d3eace0` 修复前回退全图并报告诊断，重开后恢复左半纹理，两档 Inspector 的 `invalid_uv` 均清除。双端两档共 8 帧，128 个样点零差。RI-07 覆盖创建、绑定、清除、UV 与 Tint 的 Undo／Redo，取消、非法输入和无变化操作均为零历史。 `da694ab` 的 Prefab 单键还原使覆盖实例改变 4096 像素，随源实例差异为 0。Play 首帧和 Stop 后与作者帧差异均为 0，运行时变化 4096 像素。

`d3eace0` 的缺陷定位到 `crates/me-editor/src/inspector_raw_image.rs` 的 `build`。 `da694ab` 的 `RawImageTextureRow` 为 Picker 分配行宽，`RawImageTextureActions` 提供独立操作行，`RawImageRaycast_Row` 为标签保留增长空间。完整引用提示由 `crates/me-editor/src/inspector_canvas_controls/appearance.rs` 的 `attach_tooltip` 布局。对应修复已在共享候选验证。

## 复现

在仓库根运行。命令按顺序预期退出 `0、0、0、1`。最后一条是旧候选的入口检查，日志为 `invalid RawImage authoring option`。本次复现使用 `task_2ac3f212` 输出目录。

```powershell
$t = 'G:/work/github/MEgine/tmp'
$c = "$t/shared-release-candidates"
$p = "$t/docs-artifacts/task_8573031e"
$o = "$t/docs-artifacts/task_2ac3f212-repro"
New-Item -ItemType Directory -Force $o | Out-Null
Get-FileHash "$c/d3eace0/me-editor.exe","$c/da694ab/me-editor.exe"
& "$c/d3eace0/me-editor.exe" --nographics --verify-canvas-raw-image-authoring "$p/fixture/source" assets/scenes/full.mscene.ron "$o/d3eace0-authoring"
python -B scripts/replay-canvas-raw-image.py --out "$o/fixture"
& "$c/da694ab/me-editor.exe" --nographics --verify-canvas-raw-image-authoring "$o/fixture/source" assets/scenes/full.mscene.ron "$o/da694ab-ue" --ue
& "$c/d3eace0/me-editor.exe" --nographics --verify-canvas-raw-image-authoring "$o/fixture/source" assets/scenes/full.mscene.ron "$o/d3eace0-ue-option" --ue
```

修复版首次运行引用 QA 回执中的旧 `source` 路径，因目录不存在退出 1。重新生成 21 个场景后，复跑退出 0。未触发编译或全量批次。当前候选的覆盖范围是表中的离屏回放及原始证据所列样点。

## 原帧和回执路径

以下路径相对 `G:/work/github/MEgine/tmp/docs-artifacts/`。宽度占位 `{360,200}` 对应两档独立文件。

- 两档视觉对照 `task_2ac3f212/compare-{360,200}.jpg`，左为指定候选，右为修复候选。原帧为 `task_8573031e/authoring/inspector-{360,200}.png` 和 `task_e8bf94d0/ue/inspector-top-{360,200}.png`。
- RI-UE-01 修复版复跑 `task_2ac3f212/da694ab-ue/` 中的 `ue.json`、`inspector-{top,bottom}-{360,200}.png`、`scene-{360,200}-{before,after}.png` 和 `game-uv-{360,200}-{before,after}.png`。
- RI-UE-02 同一复跑目录下 `none/`、`local/`、`wrong-type/`、`bad-uv/`、`missing-long/` 中的 Inspector 顶底原帧和 `game-before.png`。长名提示为 `long-name/{focus,hover}.png`，重绑同帧为 `missing-long/same-frame-{missing,rebound}.png`。
- RI-05 修复前后原帧为 `task_8573031e/bad-uv/{before,after}-{editor,player}-{1x,2x}/frame.png`。RI-02 三路原帧为 `task_629eedce/d3eace0/source-{1,2}x/{editor,player}/{local,tint,none}-{1,2}x/frame.png` 和 `task_629eedce/d3eace0/cook/replay-{1,2}x/player/{local,tint,none}-{1,2}x/frame.png`，同一路径的倍率一致。
- RI-UE-03 原始事务为 `task_8573031e/authoring/authoring.json`。修复版复跑目录包含 `authoring.mscene.ron`、`authoring.mscene.bin`、`game-prefab-{before,after}-revert.png`、`game-before-play.png`、`game-play-start.png`、`game-play-runtime.png` 和 `game-after-stop.png`。重开字段及 bounds 位于 `ue.json` 的 `evidence.transactions.reopen`。
