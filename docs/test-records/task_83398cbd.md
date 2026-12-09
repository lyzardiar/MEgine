# task_83398cbd 静态 3D 导航离屏原帧

依据 `task_2ee1321f` 的 NVU-07／09／12 回执及 `docs/designs/static-navmesh-3d-ue.md` §3.1、§3.2、§4。

## 变更

- `crates/me-editor/src/headless_nav3d.rs` 为 `--nav-ui-only` 增加可选的 `--nav-ui-frames`。单独执行 `--nav-ui-only` 仍走 CPU 回放。
- `crates/me-editor/src/headless_nav3d/narrow.rs` 在 880×640 布局树读取 `scene_view` 的实际矩形，并断言宽度为 372 px。通过真实滚轮与键盘路由验证窄栏，选择 N4-A、封门重烘前及 Backspace 后的三个取证时点。
- `crates/me-editor/src/headless_nav3d/views.rs` 使用 Editor Compositor 将同一布局树与 Scene 视图合成至 880×640 离屏目标，校验 Scene 绘制槽与布局矩形一致，再直接读回 PNG。

## 复现与结果

从任务工作树根目录运行。输出写入主工作区的任务证据目录，便于工作树回收后复核。

```powershell
$artifact = 'G:/work/github/MEgine/tmp/docs-artifacts/task_83398cbd'
New-Item -ItemType Directory -Force -Path $artifact | Out-Null
cargo run -q -p me-editor -- --nographics --verify-static-navmesh-3d "$artifact/ui" --nav-ui-only --nav-ui-frames *> "$artifact/ui.log"
$LASTEXITCODE
Get-FileHash "$artifact/ui/nvu-*.png", "$artifact/ui.log" -Algorithm SHA256
```

- 单包 Debug 定向回放退出 0。三张 PNG 均经 Pillow 解码校验为 880×640 RGBA。每帧日志记录 Scene 矩形 `x=304, y=177, width=372, height=439`。回放期间有编译、Vulkan 层清单和系统字体警告。
- NVU-07。N2-B、N3-B2 和 N4-A 分别显示 #2 → #1、#1 → #0、#1 → #2，均为 Unreachable、零折点，阻断虚线图元断言通过。原帧取 N4-A，滚到结果卡，断言卡片各行均在可视区域。
- NVU-09。封门触发 StaleGeometry。原帧取重烘前，琥珀提示和 Rebake 在 Scene 右下三个开关左侧，文字边界和按钮中心命中通过。重烘后恢复 Ready、加载四岛，GUID 与 sidecar 字节保持一致。
- NVU-12。200 px 的 Navigation 三页签和 Inspector 的两个导航组件共检查 68 个控件和 140 个文本标签，验证文字边界、控件大小、无重叠与滚动命中。Preview 滚动 33 px 后 Start X 仍完整可见且命中。数值聚焦屏蔽 Q/W/E/R/T/F/Delete/Backspace 的 Scene 影响。Backspace 先清空选区，再将重新输入的 `-45.8000` 改为 `-45.800`，此时取原帧。
- `git diff --check` 退出 0。

原始证据位于主工作区的 `tmp/docs-artifacts/task_83398cbd/`。

| 文件 | SHA-256 |
| --- | --- |
| `ui/nvu-07-target-island.png` | `179939e5070d887e5f482d742ac41d604b87f86d86a77470287a5b92c2537940` |
| `ui/nvu-09-stale-scene.png` | `60874fa54f576ad20092f0a34a1893d10b67f1dcc858eb66434a76ab4c59474d` |
| `ui/nvu-12-narrow-panel.png` | `f9d095c994a50a465a2708760b9e4d317d2768b134c2106151f9b561db2f141d` |
| `ui.log` | `8236dbc4ec95fbcbcd03c08b8d0c6af4d0f708e8c5dc1bb41f52263c4724fe32` |

## 待批次验证

视觉设计复核三张原帧。QA 在共享候选复跑同一入口。完整导航 Editor／Player 与 Cook 回归留待批次执行。
