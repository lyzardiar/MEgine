# task_0d5ceadf · Mixer 混响冻结候选视觉走查

**离屏回放通过，RV-07 视觉与输入有覆盖缺口。** 冻结 Editor 退出 0，报告 12 项均通过，其中 RV-07 发布 14 张原帧。抽检两张缩小组合图，确认 560 px 右栏排布、200 px 长名换行和错误提示。完整判定依据为生产 UI 树、键盘回放、保存文件和对应原帧。Cook 与包内 Player 由共享验收单负责。

## 候选与回放

- QA 共享候选 `c2d6a7e7d33ef89cd4bbb4396ed16108d55d9509`，实际二进制源码 `b92cd5bde59582c1f841d37da39958a226a47222`，Windows x64 MSVC Release。未重新构建。
- 清单 `tmp/shared-release-candidates/c2d6a7e/candidate.json` 的 SHA-256 为 `fc97340f8b11ab98ae5784fece65dbcfa9b4e4e1434db852583f75ba7991e4c7`。Editor `tmp/shared-release-candidates/b92cd5b/me-editor.exe` 的 SHA-256 为 `dbc26b11b004fa14e3aacd0a7d53e28d215f9ddbc525f93aeb9dd8b3a77fa380`。两者实测与 `task_8c2d8809` 一致。
- 以下相对路径基于主工作区 `G:/work/github/MEgine`。复验时使用新输出子目录。

```powershell
$root = 'G:/work/github/MEgine'
$exe = "$root/tmp/shared-release-candidates/b92cd5b/me-editor.exe"
$out = 'tmp/docs-artifacts/task_0d5ceadf/c2d6a7e/run'
$p = Start-Process -FilePath $exe -WorkingDirectory $root -ArgumentList @('--nographics','--verify-audio-mixer',$out,'--capture-audio-mixer-frames') -WindowStyle Hidden -Wait -PassThru
$p.ExitCode
```

- 首次从任务工作树传入主工作区绝对输出路径，入口拒绝，退出 1，诊断为 `output must be within tmp/docs-artifacts`。改用主工作区作为回放工作目录并传相对输出路径后退出 0。命令、工作目录和退出码见证据根 `tmp/docs-artifacts/task_0d5ceadf/c2d6a7e/` 的 `command.json`、`replay-command.json`，同级保留日志。
- `run/audio-mixer-editor.json` 的 SHA-256 为 `27b1e2592e61fb3a82175347059d6d44402a3b06a22fc2594555695227750813`。查看 `checks.RV-07.evidence`。原帧路径为证据根下 `run/rv-07-frames/<文件名>`，14 张均为 1000×1400。保存原件为 `run/rv-07.saved.AudioMixer.ron`，SHA-256 `6fdbb3bbdf156995d0aafda1ec8d325f65e52d219a82c9e9cf2b92d45071cd90`。

## 逐项判定

| 规格 | 结果与证据 |
| --- | --- |
| 分组归属、添加、快照 | 通过。Sfx 空槽显示 No Reverb，点 Add 后安装默认值，焦点到 Bypass。Enabled、25%、1.2 s 和快照共用说明存在。切换快照后旁路和两个参数不变。Weapons 初始归属及空槽更新通过 UI 树断言。Master 显示不可用说明且无混响操作。原帧 `empty.png`、`enabled.png`、`bypassed.png`、`master.png`。 |
| 参数、旁路、事务 | 通过。右键提高 Wet 1 个百分点，接受 62.5% 与 2.4 s，重复提交 2.4 s 不增历史。滑杆驱动三次预览，只记一次事务。旁路仍显示 75% 和 2.4 s，撤销／重做恢复旁路位。移除清空插入并聚焦 Add，撤销恢复参数和旁路。原帧 `bypassed.png`。 |
| 保存、重开、稳定 ID | 通过。编辑显示 Unsaved changes，成功保存并重开显示 Saved。Sfx `178d5335-087e-5da5-a61f-587c81a45185` 持久化旁路、Wet 0.75、Decay 2.4 s。Weapons `2bb7b695-b097-5d58-8562-07217bcb925a` 持久化启用、Wet 0.25、Decay 1.2 s。原帧 `saved-reopened.png`，配置见 RON 原件。 |
| 写保护与保存失败 | 写锁路径通过。版本 999 回退后显示 Read-only、具体原因和 Reload After External Fix。Add 和 Save 禁用，通用回放直接发送保存命令也被拒绝。原帧 `read-only.png`。可写状态下的保存失败提示和失败后脏标保留缺动态证据。 |
| Play 临时修改和 Stop | 通过。Music 空槽禁用 Add，Sfx 显示临时说明并禁用 Remove、Save、Undo、Redo。Play 中取消旁路、Wet 改为 90%。Stop 恢复作者旁路、35%、2.4 s、未保存状态和撤销／重做深度 `[1, 1]`，两种历史操作可继续执行，已保存 RON 字节一致。原帧 `play-empty.png`、`play-temporary.png`、`stopped.png`。 |
| 键盘、非法提交、Esc | 已覆盖部分通过。实际按键验证 Bypass → Wet → Decay，Shift+Tab 返回 Wet。三档焦点表均为 Bypass → Wet → Decay → Remove。Wet 101 与 Decay 0.1 显示对应错误、保留字段焦点、历史不增加，并发送 Esc。Wet 下一帧显示提交前的 62.5%。Decay 的 Esc 清除后缺独立树断言及原帧。原帧 `invalid-wet.png`、`invalid-decay.png`。 |
| 三档布局与滚动 | 已覆盖部分通过。560、300、200 px 的混响区宽分别为 326、284、184 px。生产树断言参数、滑杆、单位和操作控件处于内边距内，数值与单位、滑杆互不重叠。200 px 参数滑杆下置，长组名在原帧换行。200×300 px 视口中 Decay 焦点可滚入视口。该短视口的 Remove 露出缺对应断言或原帧。原帧 `reverb-560.png`、`reverb-300.png`、`reverb-200.png`。 |

## 补证项

- `crates/me-editor/src/headless_audio_mixer_reverb.rs` 的 `check_reverb` 补充可写且有脏改动时的保存失败回放。保存前制造磁盘冲突，通过 `audio_mixer_input.rs` 的 `Btn_SaveAudioMixer` 触发 `audio_mixer_actions.rs` 的保存保护，断言原因可见、Unsaved changes 保留。沿用上面的回放命令在补证候选上生成失败原帧。补证前保留本候选未覆盖判定。
- 同模块的 `check_reverb` 补齐非法提交后 Esc 的双字段即时断言和 Remove 的实际键盘到达。 `reverb_layout` 补齐 200×300 px 视口下 Remove 完整露出。当前证据覆盖主规格指定的普通快照切换，UE 状态契约中的试听和过渡快照、写锁与 Play 叠加、Project Settings 入口缺本候选的专用回放或原帧。
- 本次只提交本分片。设计基准为 `docs/designs/audio-mixer-group-reverb-ue.md` 和 `docs/designs/audio-mixer-group-reverb.md`。后续按共享验证批次补缺，原始产物已保存在上述本地路径。
