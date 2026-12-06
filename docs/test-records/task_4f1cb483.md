# task_4f1cb483 AMX-11 离屏整窗抓帧

按 [音频混音界面规格 §4.3、§5](../designs/audio-mixer-snapshots-ue.md) 接续 `task_93ca855e`。核对并复用 `subtask_45a7e626` 临时探针的生产布局树、输入路由、Editor 合成器和 GPU 回读。源探针 SHA-256 为 `befcf464cee38fb8b41df97df495d51c146c570135977c59306ac6fc386dcaa5`。

## 变更路径

- `crates/me-editor/src/headless_audio_mixer.rs` 在正式 `--verify-audio-mixer <dir>` 入口识别显式的 `--capture-audio-mixer-frames`，沿用 `--nographics`、产物目录校验及失败退出码。
- `crates/me-editor/src/headless_audio_mixer_ui.rs` 在 AMX-11 的生产布局与输入回放节点取帧，覆盖三档 Mixer、Inspector 失效路由和拾取、条带 Out、暂停时设备失效。
- `crates/me-editor/src/headless_audio_mixer_window_frames.rs` 按工作区根节点尺寸渲染和读取 PNG。一组抓帧复用同一个无头 GPU 和 Editor 合成器，AMX-11 断言通过后将整组 PNG 发布到 `<dir>/amx-11-frames/`，并在 AMX-11 回执中写相对路径和图像尺寸。重复指定已有抓帧目录会失败，已发布的 PNG 会保留。

## 定向 Debug 实测

产物位于 `tmp/docs-artifacts/testing-batches/audio-mixer-snapshots/task_4f1cb483/`，其中 `run.log` 记录执行输出，`run.exit` 记录退出码。

```powershell
cargo run -q --locked --offline -p me-editor --bin me-editor -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/testing-batches/audio-mixer-snapshots/task_4f1cb483/editor --capture-audio-mixer-frames
```

首次执行同一命令时未加 `--offline`，退出码 101。编译 `cfg-if` 时共享缓存的依赖输出路径报 Windows 错误 3，产物入口未执行。首轮日志及退出码保存在 `initial.log`、`initial.exit`。

重试退出 0，AMX-01～11 通过 11/11，Editor 生产 PCM MX-01～08 通过 8/8。离屏 Vulkan 适配器为 AMD Radeon RX 6800 XT，日志有已有代码未使用项、Vulkan 层注册表查询及系统字体解析警告。

| 图像（`editor/amx-11-frames/`） | 尺寸 | SHA-256 |
| --- | --- | --- |
| `mixer-560.png` | 1000×1400 | `2261eb6755e66f6915072db89d797d5390dea9ead94df04d393daf825178ca59` |
| `mixer-300.png` | 1000×1400 | `912122367a2f78b4485d7d0e56666154a36a4704deb605b0681cc864bbcb0b3a` |
| `mixer-200.png` | 1000×1400 | `31538a36597b66d0e08be3b3e2bd86d5e716ac50bb2dd5b4c6b5a0089a48a08a` |
| `inspector-200-picker.png` | 1000×1600 | `fd52cb5fdbea8afa500550116c51d53aa62d60baa7b4048abfb6d0835b12c4b7` |
| `inspector-200-fallback.png` | 1000×1600 | `0fce5b7ca409ccea62511b44b5f30757fa75ccb12fe20bafc82c763319eb523b` |
| `mixer-560-out.png` | 1000×1400 | `f0d3ea0b66251bf2f9d8b9ec096d6a2fa0bc4ca36da3187a302b603006e2aaa5` |
| `mixer-300-out.png` | 1000×1400 | `ec6914080c54e56a63a520c5f91b993b10c3511e4cd5f3bbd5c5845f096d6359` |
| `mixer-560-paused-device-lost.png` | 1000×1400 | `194624c1d70d4f0f63d90625737ec2048709fa796cb47b17f19ce7c5a7d559f7` |

- V1 通过。Mixer 三档分别通过 60／45／42 个按钮的几何与正反焦点环检查。200 px Inspector 净宽 184 px，验证 9 个按钮和 6 个拾取焦点位置，覆盖长失效组名、Master 回退、搜索重绑及撤销。拾取帧保留了前序探针记录的夹具音频资源缺失提示。
- V2 通过。560／300 px Out 菜单显示 `Weapons (0.50) → Sfx (1.00) → Master (1.00)`，路径增益 0.500（−6.02 dB），Master 固定，循环和超深候选不可选。
- V3 通过。暂停并模拟设备失效后，快照过渡维持 50%，显示 1 个语音及 Solo-Muted、Pass-Thru，单步 800 帧后回执为 52%。
- `python -B <产物目录>/check_frames.py <产物目录>/editor` 退出 0。8 张 PNG 均通过解码、尺寸、非空画面及报告路径检查。与 `subtask_45a7e626` 的 8 张对应整窗逐像素比较，RGB 全部一致，统计见 `probe-comparison.log`。AMX 报告 `editor/audio-mixer-editor.json` SHA-256 为 `a80a3e9af001ebc7de0ba3e3e04bc3f127a4f1492a6ae9fd91a3f07cb027dc46`。PCM 报告 `editor/receipt.json` SHA-256 为 `add500e298a4e7e0b6ed59557d344939b838925c2d9fd596610dba576bea87b3`。
- 共享 Debug `me-editor.exe --nographics --capture-audio-mixer-frames` 实测退出 1，提示需要 `--verify-audio-mixer <dir>`。以带抓帧命令的同一夹具，将输出改为 `<产物目录>/editor-no-frames` 并省略抓帧选项，退出 0，AMX-11 通过且没有 `amx-11-frames/` 或 `window_frames` 回执字段。
- 原始证据保存在主工作区同相对目录。暂存区文档路径仅包含本任务记录，`git diff --cached --check` 退出 0。

## 待批次验证

`task_93ca855e` 在冻结的集成 Release 候选上复跑同一入口，并使用本任务生成的整窗证据命名核对 V1～V3。实体声卡听感和热插拔属于规格中的 AMX-DESK-01。
