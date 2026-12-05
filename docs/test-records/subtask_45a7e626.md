# AMX-11 离屏整窗取证

- 冻结候选源码 `3c8c9e6467cc40647bfe9e9b5a4ddf9c1fc86f16`，本工作树 `20cddaf7884c27f8284cac807a6f827c154aa2ba` 相对该候选仅含测试记录，业务源码相同。冻结 Editor SHA-256 `b4fc52d48befb6ed5d4c1876b3c19587907dde109d3c372c5017d1be71a893ef`，与 candidate.json 一致。
- 临时探针 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/visual/headless_audio_mixer_ui.probe.rs`，SHA-256 `befcf464cee38fb8b41df97df495d51c146c570135977c59306ac6fc386dcaa5`；相对候选 `crates/me-editor/src/headless_audio_mixer_ui.rs` 增 17 行，利用原 AMX-11 布局树、无头 GPU 与离屏目标抓帧。业务源码已恢复，冻结候选未覆盖。探针 Release Editor 为同目录 `me-editor-probe.exe`，SHA-256 `bb122ad3eac2148db31cfd05c51b6921e66fb47186dcf46be57f8a4c09ac023b`。
- 构建：`cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short`，退出 0，7 分 49 秒；2 条已有代码未使用警告。运行：`G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/visual/me-editor-probe.exe --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_45a7e626/run`，退出 0；`Audio Mixer Editor: 11 passed, 0 failed`。全程离屏。
- 回执：证据目录下 `audio-mixer-editor.json` SHA-256 `61da5f0e29a45fa2bddcbad819217cb2ed0ff721da894bd5e4d5affd7de5245e`；`receipt.json` SHA-256 `add500e298a4e7e0b6ed59557d344939b838925c2d9fd596610dba576bea87b3`。
- 图像都在 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/visual/`。Mixer 原图尺寸 1000×1600，但实际布局高度 1400，底部 200 行均为单色 RGB(8,10,14) 清屏区域。`-window.png` 是原图完整窗口矩形 `(0,0,1000,1400)` 的无缩放裁切；所有原图也保留。Inspector 原图为 1000×1600，未裁切。

| 窗口图 | SHA-256 |
| --- | --- |
| `mixer-560-window.png` | `d727d9bda09722aa97d6ff3056a4837066fb80cec577054c51f11ee3e3f5d849` |
| `mixer-300-window.png` | `805fba579aaab22c126605a22be43abee7f4ede1de0cd0fec94da451b66fade0` |
| `mixer-200-window.png` | `2430c6a0f0e44dabd07fe6934309e9df7e3e5de65481bd38a1bad8a16ae344ec` |
| `mixer-560-out-window.png` | `f8b2c5d6896033acf6923dd87c4df310b35a7fd743e79578235c76b753a0a95d` |
| `mixer-300-out-window.png` | `ab0804baf3de5b5d65b4976bae1be450496a8e583dd2111bf1b548a488bbe398` |
| `mixer-560-paused-device-lost-window.png` | `d4cd0bcfc98fb22b80b7959a31de93329b94ba0b5e0e1ac5411332916a46de44` |
| `inspector-200-fallback.png` | `0fce5b7ca409ccea62511b44b5f30757fa75ccb12fe20bafc82c763319eb523b` |
| `inspector-200-picker.png` | `fd52cb5fdbea8afa500550116c51d53aa62d60baa7b4048abfb6d0835b12c4b7` |

- V1 通过：Inspector 200 px、控件净宽 184 px；长失效名、Fallback: Master 和路由拾取显示，9 个按钮、6 个拾取焦点位置通过；Mixer 裁切命中与键盘滚动显露通过。已抽检拾取窗口图。该图另显示夹具音频资源缺失警告，此项不作为音频资产加载通过的证据。
- V2 通过：560／300 px Out 窗口图与回执覆盖路径 `Weapons (0.50) → Sfx (1.00) → Master (1.00)`，增益 0.500（-6.02 dB）；Master 固定，环路候选不可选。三档分别通过 60／45／42 个按钮几何及正反焦点环。
- V3 通过：暂停设备失效窗口图抽检可见 50% 和 Headless 48kHz Device Lost；回执确认暂停进度 50%、单步后 52%、1 个语音、Solo-Muted 和 Pass-Thru。
