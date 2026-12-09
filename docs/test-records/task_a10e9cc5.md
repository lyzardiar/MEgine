# task_a10e9cc5 渲染纹理按钮文字

## 变更

- `crates/me-editor/src/render_texture_ui.rs` 让标签填满按钮内容区并居中显示。横排按钮按字体实测宽度分配空间，标签保持 `::label` 命名并透传指针命中。
- `crates/me-editor/src/headless.rs` 增加 `--inspector-scroll <px>`，可在固定窗口尺寸捕获 Inspector 下方控件。
- `crates/me-editor/src/headless_render_texture/authoring.rs` 检查标签尺寸、裁切、重叠及启用按钮中心命中，并断言预设按 3＋2 排列。补充模拟 256 px 设备上限时的显存估算和磁盘值保护检查。
- `docs/designs/camera-render-texture-ue.md` 依 Round 3 §1 更正渲染纹理预览视口为 `10`，列明 Tile Inspector `7` 与 Frame Debugger `6`。

## 冻结候选复现

从任务工作树运行。证据保存在主工作区 `tmp/docs-artifacts/task_a10e9cc5/`。

```powershell
$main = 'G:/work/github/MEgine'
$out = "$main/tmp/docs-artifacts/task_a10e9cc5"
$before = "$main/tmp/shared-release-candidates/b92cd5b/me-editor.exe"
$fx = 'assets/camera-render-texture'
& $before --nographics --capture-editor "$out/before-asset.png" --mscene "$fx/IsolationAndResize.mscene.ron" --inspect-asset camera-render-texture/MiniMap256.rendertexture.ron --width 880 --height 640 --game-tab --stats
& $before --nographics --capture-editor "$out/before-image.png" --mscene "$fx/FeedbackLoopAndRecovery.mscene.ron" --select UiImage_Self --width 880 --height 640 --game-tab --stats
```

两次退出 `0`。`before-asset.png` SHA-256 为 `c06dccb3efa4e4cf784c3f7c71a8119ce89eecaa2ac80e1e552f82fb2e4cc304`，与 `task_e0a87178` 原帧一致。五个预设、Filter Mode、Depth Buffer、Revert 和 Apply 的内区均无字形像素。

UiImage 另按上游 `1024×768` 抓帧，使用第二条命令替换输出为 `before-image-1024.png`、尺寸为 `1024×768`，并省略 `--game-tab --stats`。退出 `0`，原帧 SHA-256 为 `6fa29b455a3fb2670ab2f91b80ed1a2b26d4262f84f3fdd407ac6955bc0678f3`。

## 修复后定向检查

| 命令 | 退出码与结论 |
| --- | --- |
| `cargo build -q -p me-editor --bin me-editor` | `0`。复用共享 Debug `target/`，`me-editor.exe` SHA-256 为 `afd79ba5f992e9325b1813bf65ed875d93e466bb7732372cc12064796f47f6e3`。 |
| `& $bin --nographics --verify-camera-render-texture "$out/authoring" --authoring-only` | `0`，7 组通过。CRTU-02 覆盖创建、重名、五类非法宽度、Revert、Apply、Filter Mode、Depth Buffer、Fit／1:1 和滚轮。模拟设备上限把 `512×256` 按 `256×256` 计为 `512.0 KiB`，草稿提示保留作者值，磁盘字节一致。 |
| 同一作者命令的 CRTU-11 | 三档 200 px Inspector 各检查 24 个控件和 18 个按钮标签。额外检查 880×640 已绑定 UiImage 的三个动作标签。880×640 预设实际为 3＋2，宽 58～90 px。启用按钮中心解析到父动作，裁切和重叠均为 0。 |
| `& "$out/capture.ps1" -Editor $bin` | `0`，六张 880×640 原帧均退出 `0`。脚本包含完整 `--nographics --capture-editor` 参数，并用 `--inspector-scroll` 捕获下方动作。 |
| `python -B "$out/verify-pixels.py"` | `0`。冻结版资产面板 9 个空按钮，修复版 18 个抓帧标签有内区字形像素。五个预设依次为 91、92、78、118、135 个字形像素。标签像素边界均在按钮内，涵盖 Revert／Apply、Fit／1:1、两套 Filter／Depth 文案、UiImage 的 Locate／✕／Select Producer 和断链 Clear Ref／Rebind… 。 |
| `python scripts/check-arch.py`、`git diff --cached --check` | 均退出 `0`。架构检查报告 49 个既有文件行数告警。 |

`$bin = "$main/target/debug/me-editor.exe"`。本次运行使用共享目标目录中指纹一致的构建硬链接。作者报告 `authoring/authoring-report.json` SHA-256 为 `ec19ea7cdf87be0cbbff98c530fad78039f4b909bf2b5cf8dff573080fe80428`。`pixel-report.json` SHA-256 为 `88f2f258afc73a64f747ecc6c6efaa7c39cef661b944dcb1b1a77ebb8a14aac9`，含原帧 SHA-256、逐按钮像素范围及抓帧退出码。原帧为 `asset.png`、`asset-lower.png`、`asset-linear.png`、`image.png`、`image-lower.png`、`image-missing.png`。

## Frame Debugger 与待批次验证

`& $bin --nographics --verify-camera-render-texture-runtime . S2-1 1280 720 "$out/frame-debugger"` 在原 Debug 二进制的主线程栈溢出，退出 `-1073741571`（`0xC00000FD`）。`frame-debugger.log` 保留原始失败。

`python -B "$out/stack-reserve.py" $bin "$out/editor-stack-probe.exe"` 退出 `0`。副本只改 PE32+ 栈预留字段，从 1 MiB 增至 16 MiB，SHA-256 为 `51d0d6df0d6c9c3acc5f62cc190a129dd7d30cfeff4b3d5a64aea418c970d335`。以该副本执行同一命令输出到 `runtime-S2-1`，再将用例改为 `S1-B`、输出改为 `runtime-S1-B`，均退出 `0`。S2-1 验证 `AuxCameraPass:Mirror128` 先写、主 Canvas 后读，颜色与深度附件为 `128×128`，槽 `#2`，合法步 `0` 有原帧，越界步 `6` 无输出。`runtime-S2-1/report.ron` SHA-256 为 `9ddecfca470466d7da933f089400f5984b418f188b79690a4b89aa9b082ab5e0`。S1-B 验证脚本 Resize 首帧到 `512×256`，槽 `#5` 保持，Stop 首帧恢复 `256×256`。临时二进制副本已清理。

待批次验证包含有运行中生产者的资产手动 Apply 同帧保槽、Frame Debugger 侧栏视觉、原 Debug 入口栈溢出修复后复跑，以及正式共享候选的双端回归。本次依据作者写盘和脚本 Resize 两份独立证据，手动 Apply 保槽仍无实测结论。
