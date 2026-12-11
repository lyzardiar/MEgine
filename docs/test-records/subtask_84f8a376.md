# subtask_84f8a376 · Mixer 低通作者事务

## 变更范围

- `crates/me-editor/src/audio_mixer_{low_pass,number,panel,reverb,actions,input}.rs` 和 `modal_windows.rs` 提供共用插入区、对数滑杆、十进制编辑及独立 Mixer 撤销和保存。低通位于路由读数与混响之间。
- `crates/me-editor/src/{main,control_actions,controls,keyboard,editor_audio_host}.rs` 和 `controls/window.rs` 接入指针、按键、窗口焦点与 Play 会话。
- `crates/me-editor/src/headless_audio_mixer{,_low_pass,_ui}.rs` 接入 LP-07 作者探针和离屏证据。`headless_audio_mixer_sample.rs` 由样本回放任务维护。

## 复现命令

在包含 v3 模型和低通运行时接口的集成工作树执行。使用受管 Cargo 和共享 Debug 缓存。

```powershell
cargo run -q -p me-editor -- --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_84f8a376/debug --capture-audio-mixer-frames
git diff --cached --check
git diff --cached --name-status -- docs
```

## 待批次验证

- QA 在同一冻结 Release 候选上复验 LP-07，组织 LP-01～06 双端 PCM 和 LP-08 Cook 验收。视觉岗位以同一 Editor 指纹签收 LP-UE-01～04。

## 本次验证

- 联编依赖为模型提交 `5bef02c` 与生产 DSP 提交 `24becbe`。本次临时接入的九个源文件逐个比对 Git blob，结果与这两个提交一致。接口文件 SHA-256 在 `tmp/docs-artifacts/subtask_84f8a376/interface-sha256.txt`。
- 首次联编退出 `101`。`mixer_reverb.rs` 访问 `InsertRamp::remaining` 遇到 `E0616`。音频子单将访问改为 `is_finished()`，本单以更新后的运行时快照重试。历史日志为 `tmp/docs-artifacts/subtask_84f8a376/debug-run-attempt-1.log`。
- 上述离屏命令重跑退出 `0`，共 **13 通过 / 0 失败**，含 `LP-07` 与 `RV-07`。低通实测覆盖两组稳定 ID、默认 `5000 Hz`、作者值 `1234.5 Hz`、非法 `19.9 / 20000.1`、旁路、撤销重做、移除恢复、改名换父、快照共用、Master、只读、显式保存重开和混响保留。滑杆端点和中点为 `20 / 20000 / 632 Hz`，释放新增一条撤销记录，Esc 取消新增零条。Play 临时 `777.25 Hz`，Stop 恢复作者 `1100.25 Hz`、旁路、脏标及撤销和重做深度 `[1, 1]`。
- 两处面板通过焦点实测。离屏报告记录 `560 / 300 / 200 px` 三档、15 个状态和 22 张 PNG。200 px 正向 Tab 滚至 `1242 px`，反向滚回 `996 px`，对应焦点均可命中。
- 报告、保存样本、离屏帧和退出码已归档到主工作区 `tmp/docs-artifacts/subtask_84f8a376/`。报告为 `debug/audio-mixer-editor.json`，SHA-256 为 `6cdb5791abebced4d7f6c4067e1ffaa484fa2f14b8b530d0d2cc2044c29b89fa`。离屏帧在 `debug/lp-07-frames/`，保存样本为 `debug/lp-07.saved.AudioMixer.ron`。Debug Editor 实测 SHA-256 为 `66b42d8b676964819252c2fdcc96568fca5afae143e80de600875b3cc121941a`。
- 暂存区空白检查与文档范围检查均退出 `0`。文档仅新增本记录。
