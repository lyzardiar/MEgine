# subtask_6b33220a Player 无窗口主总线 WAV 捕获

## 变更与验证范围

- `crates/me-player/src/args.rs`、`crates/me-player/src/main.rs` 接入 `--headless-audio-capture WAV` 和 `--frames N`。沿用 Player 工程解析、场景加载和脚本会话。捕获入口在建立窗口事件循环和初始化 GPU 前返回结果。
- `crates/me-player/src/audio_session.rs` 从包根加载工程混音设置，切场景时先退役并卸载旧语音，再重置混音。进入 Play 后、脚本启动前应用场景快照覆盖。
- `crates/me-player/src/audio_capture.rs` 识别 Cook 清单中的启动场景及其源路径别名，每步读取 800 帧主总线实际输出，完整写入 44 字节 RIFF 头和双声道 48 kHz IEEE Float32 PCM 后发布文件。
- `crates/me-player/src/audio_capture/tests.rs` 复用 `assets/audio-mixer-snapshots`，定向覆盖已归档场景的启动解析、正常脚本回调、12 步 9,600 帧和 76,844 字节、实际声道采样、切场景旧语音退役及初始快照覆盖。CLI 参数与模式冲突用例位于 `args.rs`。

## 实际检查与合流复验

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 25 个 crate，0 错误，38 条文件长度提示 | 0 |
| `rustfmt --edition 2024 --emit stdout crates/me-player/src/audio_capture.rs` | 捕获模块和定向用例语法解析通过，未改写文件 | 0 |
| `git diff --cached --check` | 暂存差异检查通过 | 0 |
| `cargo test --locked -q -p me-player --bin me-player audio_capture` | 隔离基线 `3b8c4f8` 编译失败，7 条 `E0425`、`E0599`、`E0609` 诊断均指向未合流的快照字段、资源和运行时方法。用例未运行 | 1 |

请在 mixer-runtime、mixer-scene 和脚本适配合流后重跑上表同一条 Cargo 命令。当前缺失项为 `SceneStartupSnapshot`、`SceneAsset::audio_startup_snapshot`、`AudioEngine::load_project_mixer`、`reset_mixer_for_scene` 和 `active_mixer_snapshot`。实际 PCM 与脚本结果待该次复验。定向用例将临时项目与 WAV 写入 `tmp/docs-artifacts/.mengine-stage-*`，退出时自动清理。真实 Release 双端生产采样由 QA 批次执行，沿用规格 §4.3 的 Cook 和离屏启动命令。以下 Player 单端复验使用已 Cook 的包根 `$PkgDir` 与 `tmp/docs-artifacts/` 下的 `$RunDir`。

```powershell
crew-build -- (Join-Path $PkgDir "me-player.exe") --project $PkgDir --scene assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron --frames 12 --headless-audio-capture (Join-Path $RunDir "player_mx07.wav")
```
