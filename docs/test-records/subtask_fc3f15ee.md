# subtask_fc3f15ee Player 叠加预热、清理与无头入口

## 变更范围

- `crates/me-player/src/{main,args}.rs` 复用常规启动时的工程、场景清单和包内场景路径解析。退出先卸载附加场景，再结束主脚本会话。CLI 新增 `--verify-additive-scene DIR [--project VERIFICATION_PROJECT]`。
- `crates/me-player/src/{scene_switch,presentation,headless_capture}.rs` 在真实帧边界消费一次待处理请求。合并后的暂存世界提供驻留引用集，预热成功后发布纹理表，复用公共槽及代数，回收被移除场景的独占槽和绑定。附加装卸沿用 Canvas 交互态，Single 继续走完整重置。
- `crates/me-player/src/audio_session.rs` 按提交后的世界增减音频挂载并停止已卸载实体的声音，保留仍被主场景使用的声音和片段。
- `crates/me-player/src/scene_switch/additive_verification.rs` 复用实际无头启动和离屏 Presentation。读取渲染器的驻留槽及代数，在预热完成到发布前注入失败，使用公共探针生成 `verification.json`。

## 本任务检查

对 7 个 Player Rust 源文件运行 `rustfmt --edition 2024 --emit stdout --config skip_children=true <变更文件>`，退出 0，格式化结果丢弃。执行 `git diff --check`，退出 0。

## 合流及批次待测

当前任务工作树的基线尚未包含同批 `me-scene` 场景事务和公共探针接口。待合流后执行单包检查。由 `task_d451ba5c` 使用冻结的 Player 候选执行 A1–A5 及 Single 回归。

```powershell
cargo check -p me-player --message-format=short
me-player --nographics --verify-additive-scene tmp/docs-artifacts/subtask_fc3f15ee/player
me-player --nographics --verify-project-scene-list tmp/docs-artifacts/subtask_fc3f15ee/single
me-player --nographics --verify-project-scene-list tmp/docs-artifacts/subtask_fc3f15ee/single --verify-single-render-residency
```

待核对 `tmp/docs-artifacts/subtask_fc3f15ee/player/verification.json` 中的驻留代数、主脚本计数、注入错误、Single 析构顺序与退出流水，以及 `tmp/docs-artifacts/subtask_fc3f15ee/single/` 下的旧入口回执。本任务未生成运行产物，离屏 GPU 与发布运行结果仍待验证。
