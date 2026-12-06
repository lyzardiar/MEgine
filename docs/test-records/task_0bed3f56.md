# task_0bed3f56｜Animator 二维方向混合树侧栏全名复审

[BT2D-03](../designs/animator-blend-tree-2d-directional.md#3-编辑交互bt2d-03) 全名缺口复审通过，关闭 `task_888034f9` 的对应失败项。按规格 §5 复用 [QA 冻结回执](task_fe9d1c4e.md) 的 Editor 与原帧。QA 远端 `agentcrew/task_fe9d1c4e` 核对为 `51ce75691fc677e222e108af6e3298f2d752ccf1`。

## 候选与证据

共享根为 `G:/work/github/MEgine`。候选是 Windows x86_64 MSVC Release `a7cb7cd365eb34a45a2619d2a869553697289ac2`，经 Git 祖先检查确认包含修复 `85fd828050e9037187bbbb1a3691fb59a8ff9d34`。

| 相对共享根的文件 | 本次复算 SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/a7cb7cd/candidate.json` | `338315ca8c89ecff0d549366f27d0fc5e61390e9a65253cfb94fc5360829cdf8` |
| `tmp/shared-release-candidates/a7cb7cd/me-editor.exe` | `e4207151cafc84acde45f279b167523e2b11ca9143959f14d56018b3109bcf66` |
| `tmp/docs-artifacts/task_fe9d1c4e/sidebar-evidence.json` | `43ba9ece8fe3f2cef9452ada6ddc2718449345bce0dc568a899d4a55c0b02b5a` |

原帧与同名 JSON 位于 `tmp/docs-artifacts/task_fe9d1c4e/sidebar/{228,200}/`，各行所列文件名均有 `.png` 和 `.json`。

| 控件 | 键盘聚焦 / 鼠标悬停 | 228 px（聚焦 / 悬停） | 200 px（聚焦 / 悬停） |
| --- | --- | --- | --- |
| X Float | `long-x` / `long-x-hover` | 通过 / 通过 | 通过 / 通过 |
| Y Float | `long-y` / `long-y-hover` | 通过 / 通过 | 通过 / 通过 |
| Center Clip | `long-center` / `long-center-hover` | 通过 / 通过 | 通过 / 通过 |
| 第四行方向 Clip | `short-long-name` / `short-long-name-hover` | 通过 / 通过 | 通过 / 通过 |

- 16 项均核对触发控件、完整字符串、关闭省略以及提示边界。两档视口分别为 475×300 和 417×300，全部提示矩形完整落在视口内。200 px 的 `long-center-hover.png` 可读完整两行文字，提示框为 417×39 px。228 px 的 `short-long-name.png` 可读第四行 Clip 全名，提示框底边 y=298。两档方向行均滚入 182 px。
- 16 份 JSON 的提示节点均为 `hit_test_transparent: true`。冻结候选的[提示构建](../../crates/me-editor/src/inspector_anim2d_blend/ui.rs#L277)设置该属性，[命中测试](../../crates/me-ui/src/tree.rs#L310)在 popup 优先级判定前跳过该节点，确认穿透。悬停原件来自先移开 Animator 焦点再触发鼠标的独立路径。穿透依据节点实测属性与冻结源码核对。
- 两档同时复核排序、Tab 后和删除邻行的三个焦点检查点。反向 Tab 和删除撤销沿用同候选 QA 的离屏断言。

## 快速检查

本次对原件再次运行 QA 校验器，退出 `0`。两档共 16 项通过，重算的 PNG／JSON SHA-256 及几何索引与 QA 索引逐字节一致。复审副本位于 `tmp/docs-artifacts/task_0bed3f56/sidebar-evidence.json`，日志位于同目录的 `review.log`。

```powershell
$artifacts = 'G:/work/github/MEgine/tmp/docs-artifacts'
$qa = "$artifacts/task_fe9d1c4e"
$review = "$artifacts/task_0bed3f56"
python -B "$qa/check-sidebar.py" "$qa/sidebar" "$review/sidebar-evidence.json"
```

本单只提交本记录，原帧和索引留在共享临时目录。复用已签收的构建及离屏回放，本次未重新构建或抓帧。BT2D-03 全名范围无待测项。
