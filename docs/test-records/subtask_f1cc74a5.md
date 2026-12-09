# subtask_f1cc74a5：共享 Release 导航复验

- 候选提交：`e33fbfafbae119342aa3eb1f453bc6415e5f55e8`，目标 `x86_64-pc-windows-msvc`，Release，默认 feature。
- 候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/candidate.json` SHA-256：`6ec1f1e7473110dc4aceeba50ececfd7c46c7461728fbb6ae907304174e0fe10`。
- 冻结 Editor `G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/me-editor.exe` SHA-256：`70e0911095c7fdb98730aa793a22f5b97af2918f8004518260dc4a0a456c76ed`。未修改业务源码。
- 工作目录：本任务工作树根目录。证据根目录：`G:/work/github/MEgine/tmp/docs-artifacts/task_a7e31425/nav/`。

## 命令与实际结果

```powershell
& G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/me-editor.exe --nographics --verify-static-navmesh-3d G:/work/github/MEgine/tmp/docs-artifacts/task_a7e31425/nav/stage --nav-ui-only
& G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/me-editor.exe --nographics --verify-static-navmesh-3d G:/work/github/MEgine/tmp/docs-artifacts/task_a7e31425/nav/capture
```

两条命令退出码均为 0，输出分别保存为 `nav/replay.log` 和 `nav/capture.log`，SHA-256 分别为 `41f043006bd28b374f23a60bd148b618a1a29a3d45b444fc99c64433681bd337`、`a6609d7de932e9d39e023bd492424992ecd39dde6e60071e7bec73dd87e960ad`。

- NVU-07 通过：N2-B #2→#1、N3-B2 #1→#0、N4-A #1→#2，均不可达、零折点，断言结束多边形为空及阻断虚线。
- NVU-09 通过 CPU 布局与操作断言：Scene 右下提示和 Rebake 排在三个开关之前，标签未裁切，按钮中心命中；重烘后 Ready、四岛，GUID 和 sidecar 字节保持一致，提示消失。该探针未显式断言 Scene 宽度为 372 px。
- NVU-12 通过：880×640、200 px 栏，68 个控件和 139 个文本标签；滚动后命中、焦点隔离和 Backspace 全选清空／逐字符删除均通过。
- 完整离屏模式生成 20 张 Scene、Game 和播放 PNG 原帧，目录 `nav/capture/`；逐帧路径和 SHA-256 见 `nav/frames-sha256.txt`，该清单 SHA-256 `05a8037d739d14622a6540a6f64123eb389d3c80d62e4d991dc373cbc1e7a321`。
- 缺失证据：`--nav-ui-only` 在 `crates/me-editor/src/headless_nav3d.rs:53` 直接返回 CPU 探针，未输出 NVU-07/09/12 专用界面原帧；完整模式的原帧是 Scene/Game 渲染，不证明 372 px 提示或 200 px 栏的实际像素。需程序补充同状态离屏界面抓帧和 372 px 明确断言后复验。
- `replay.log` 有系统字体 `mstmc.ttf` 格式警告；本次断言未失败。
