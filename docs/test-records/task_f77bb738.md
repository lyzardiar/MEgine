# task_f77bb738 音频混音作者界面与生产控件探针

验收依据为 `docs/designs/audio-mixer-snapshots-ue.md` §2～4.3 以及 Git 历史 `b5fe9e5:docs/test-records/task_a7e4fc46.md` 中的 V1～V3。当前任务从该历史提交读取原走查记录。

| 范围 | 变更路径与实现 |
| --- | --- |
| V1 | `crates/me-editor/src/inspector_audio_routing.rs`、`audio_importer_ui.rs`。Output Group 与失效提示按实际字体宽度换行，保留完整组名、Master 回退原因、各级增益及串联乘积。拾取按完整路径筛选，恢复按钮为 184 px 单列。 |
| V2 | `crates/me-editor/src/audio_mixer_panel.rs`、`audio_mixer_input.rs`、`audio_mixer_actions.rs`、`workspace.rs`。560／300 px 档的每条通道提供输出切换，Master 固定输出到设备。既有拓扑校验用于禁用自身、后代和超深候选。选定父组通过 Mixer 历史提交。菜单关闭后恢复焦点，键盘导航可滚动显露裁切控件。 |
| V3 | `crates/me-audio/src/mixer_graph.rs`、`mixer_snapshot.rs`、`voice.rs` 和 Editor 混音器面板。过渡百分比取音频渲染器已推进的样本帧。面板显示快照对、曲线、暂停、3 px 进度条、运行语音、独奏隔离／透传和设备状态。分组缩进与孤儿告警加入零圆角细线。 |
| AMX-11 | `crates/me-editor/src/headless_audio_mixer.rs`、`headless_audio_mixer_ui.rs`、`headless_audio_mixer_audition.rs`。从正式工作区构建三档 Mixer 和 200 px Inspector，核验按钮及装饰节点的中心／边缘命中、完整正反焦点环、筛选、裁切、单笔调父与场景重绑撤销、过渡暂停与设备失效续跑。 |

## 验证与复现

从任务工作树根运行，Cargo 使用受管构建队列和共享增量目录。

```powershell
git diff --check
cargo check -p me-editor --tests --locked --message-format=short
cargo test --locked -q -p me-editor --bin me-editor amx_production_controls
cargo test --config profile.test.package.me-audio.codegen-units=127 --locked -q -p me-editor --bin me-editor amx_production_controls
```

定向探针通过后写入 `tmp/docs-artifacts/task_f77bb738/amx-11.json`。夹具在临时目录内复制，版本库中的项目与场景资产保持原样。

- `git diff --check` 退出 0。
- `cargo check -p me-editor --tests --locked --message-format=short` 退出 0。报告既有的 `me-nav` 工作区未使用依赖和两处 Editor 死代码警告。
- 常规单例两次退出 1。测试构建命中旧 `me-audio` 增量产物，`audio_mixer_panel.rs` 报五处 `E0599` 并引用旧源码行号。按 `docs/test-records/task_cb208f35.md` 的方式更新本任务工作树三个音频源文件的时间戳后，受管队列内仍复用了旧产物。上面的第三条 Cargo 命令只调整 `me-audio` 的代码生成配置，继续复用同一共享构建目录。
- 使用该配置的首次单例编译通过，测试退出 1。生产树发现 Music 的 Out 按钮与其他控件重叠。随后用 `UiTree::set_style` 将控件尺寸、换行及滚动偏移同步给布局引擎，并补充重叠诊断。
- 布局修复提交 `7b3c7df` 的定向单例退出 0，1 项通过、0 项失败。560／300／200 px 档分别验证 60／45／42 个启用 Mixer 按钮及同等数量的正反焦点停靠点。200 px Inspector 的路由区域验证 9 个按钮和拾取器 6 个焦点停靠点。合计 750 次装饰节点中心和边缘命中采样，裁切控件经键盘滚动后可命中。
- 自身、后代和超深候选均禁用。调父入 Mixer 撤销栈 1 笔，重绑和重置各入场景撤销栈 1 笔。快照显示 `Default → CombatFocus (50% · Linear · Paused)`，进度填充为 272 × 3 px，单步后显示 52%。Weapons 显示 1 路语音，Music 显示 Solo-Muted，Sfx 显示 Pass-Thru。模拟设备失效后显示 `Headless 48kHz · Device Lost`，保留暂停进度并可继续单步。
- 本地报告 `tmp/docs-artifacts/task_f77bb738/amx-11.json`，SHA-256 为 `c505ea6b40624ff4aa1d0ac8e49ba227580c896bf5f843b32ba6351c8b2c95f2`。

## 待批次验证

QA 在合入候选运行完整 AMX 和双端 PCM 回归，核验多屏 DPI、实际字体渲染与不同宽度的长组名。设备切换自动化使用模拟失效，USB／蓝牙物理重连属于硬件验收。
