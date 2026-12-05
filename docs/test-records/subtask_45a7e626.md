# AMX-11 离屏整窗证据：待完成

- 范围：`docs/designs/audio-mixer-snapshots-ue.md` §4.3、§5，`docs/test-records/task_93ca855e.md` 的 AMX-11 V1～V3。
- 冻结候选：`3c8c9e6467cc40647bfe9e9b5a4ddf9c1fc86f16`；本工作树 HEAD `6575aa028923772aba92cb748aaa31f8f12dd9e6`，相对候选仅增加上游测试记录，业务源码一致。候选 Editor 实测 SHA-256 `b4fc52d48befb6ed5d4c1876b3c19587907dde109d3c372c5017d1be71a893ef`，与 candidate.json 一致。
- 已准备临时探针 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/visual/headless_audio_mixer_ui.probe.rs`，SHA-256 `befcf464cee38fb8b41df97df495d51c146c570135977c59306ac6fc386dcaa5`；相对候选的 `crates/me-editor/src/headless_audio_mixer_ui.rs` 增加 17 行，使用既有 AMX-11 夹具与 `GpuDevice::new_headless` 及 `OffscreenCaptureTarget`。业务文件已恢复；未覆盖候选。
- 构建命令：`cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short`。实际只输出受管队列等待前置编译释放锁，等待约 10 分钟后取消；未开始编译，无编译退出码、探针二进制或二进制指纹。不得视为构建通过或代码缺陷。
- 后续在同候选源码应用该探针，复用共享 target 运行上述命令，然后运行 `me-editor.exe --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/<新运行目录>`；把生成的 PNG 和回执复制到 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/visual/`，登记可执行文件指纹、图片尺寸及 SHA-256、命令退出码并检查图像。
- V1 裁切与回退、V2 条带 Out 与路径、V3 暂停进度与设备状态：上游几何／状态回执已有通过记录，本次整窗图和视觉判定均未执行，560／300／200 px Mixer 及 200 px Inspector 拾取图均未产出。不得将上游回执当作本次图像验收通过。
- 风险：探针尚未编译或运行，接口兼容及抓帧内容均未经确认。原始证据目录只含探针源码。
