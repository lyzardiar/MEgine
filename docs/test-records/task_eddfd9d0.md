# task_eddfd9d0：PN-05 Release Inspector 补帧

- 验收源码 `f646f1545d6960c710b3bdc7170890aed0fbbbfe`，tree `73d54ac5cc51923495e2b9a41a87bf128010872f`；验收时本地 `origin/rewrite/v2` 同 SHA。与 `64f1cde` 相比有 Inspector 抓帧相关源码变更，不能复用该 Editor。
- 共享候选 `G:/work/github/MEgine/tmp/shared-release-candidates/f646f15/candidate.json`，Windows x86_64 MSVC Release Editor `me-editor.exe` SHA-256 `214517476fabfaf360fc73ea29cb35bf58ff990edc07465c56aba0c3d5dfd4bd`；Cargo.lock SHA-256 `f1fb6359d1d5cb4cdab41ee90ee44503d601c63fbef9291640d0a1a03de49801`。源码未修改。
- 构建：设置 `CARGO_TARGET_DIR=G:/work/github/MEgine/target`，执行 `crew-build -- cargo build --locked --offline --release --message-format=short -p me-editor --bin me-editor`；日志 `G:/work/github/MEgine/tmp/docs-artifacts/pn05-eddfd9d0-build.log` 显示 `Finished release profile`，包装器退出码未捕获，不将其记为已测得的 0。候选从共享 target 冻结，后续无头运行验证该文件可执行。
- 夹具 `assets/particles-2d-noise/assets/scenes/Noise.mscene.ron` SHA-256 `f4a3e74393bb2ad94bf45b5ad3b9a3a14488121a11cb46d6558533c38083791d`；旧见证 `G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_3c55031b/final-v48/Legacy44.mscene.bin` SHA-256 `72ec055fce9b2af71aeb1fa1ebbe36f73c0a16d9d5ddb11a2c121623be46d2d2`，`Legacy45.mscene.bin` SHA-256 `ecee31ea369a9d19ca5f7c082f79bd3dc6eb3de3a6df317423e50427e7915613`，分别通过 `ME_PARTICLE_NOISE_LEGACY_WITNESS`、`ME_PARTICLE_NOISE_INTERPOLATION_WITNESS` 指定。
- 首次用绝对输出路径执行失败退出 1：`particle noise evidence output must be under tmp/docs-artifacts`，失败日志位于共享证据目录 `editor.log` 的原始版本（后续复制前已覆盖）；改为仓库相对路径后执行 `G:/work/github/MEgine/tmp/shared-release-candidates/f646f15/me-editor.exe --nographics --verify-particles-2d-noise tmp/docs-artifacts/particles-2d-noise/task_eddfd9d0/editor`，退出 0；fixed 10、cadence 6、legacy44 6、legacy45 6，failures 0。日志、退出码、报告及原帧复制至 `G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eddfd9d0/`。
- `python tmp/docs-artifacts/particles-2d-noise/task_eddfd9d0/check.py` 退出 0：四份 PNG 文件头均为 880×640，报告 Inspector 裁剪区 `[680,69,200,547]`；频率聚焦草稿 2.5／作者值 1、提交 2.5、聚焦错误 65／作者值 2.5、禁用且三值保留四个状态均与回放记录对应。报告 SHA-256 `45e802ad43b939105ce5ad0febb8b2f6081763ac58eaf72f3bd800a3df07ab24`。

| 原帧 | SHA-256 |
| --- | --- |
| inspector-frequency-focused.png | `2b1b6c58165a445dcdefa02a8b03871c37863c2d0549b3a386fb2a1d42a130b3` |
| inspector-authored-values.png | `258e708001875896761112ab7eccbb97276f72f77fc1ab72b0fd6f1b94180d8e` |
| inspector-frequency-error.png | `d18cf485f40cdd63f1a80b90a56803e8790017eb4a94dcfb0d303eb4be702e1a` |
| inspector-disabled.png | `02c48c01361a577083a56c7e0785cd04ec91cd55b26843e4b789f844d92cb8e2` |

- 上述四个指纹与 task_9dead32a 的 Debug 原帧一致。旧 `5651798` 的预览与双端回执见 `docs/test-records/task_eeebe6b2.md`，同一 Noise 夹具和锁文件指纹一致；但后续粒子模拟、子发射器、Player 与 Inspector 回放源码存在差异，旧结果仅作为该候选历史证据，不宣称覆盖本候选。未重跑双端，符合本单仅补帧范围。
- 交 `task_939f11e9`：使用上述共享候选 Editor、共享证据目录原帧及报告进行独立视觉走查；该视觉结论不在本单机器对账中代签。

## 后续主干与候选复核

- 复核时本地 `origin/rewrite/v2` 为 `4cd72c43f99d4d0df11c85ca5133c80fad715800`；`git diff --stat f646f15 origin/rewrite/v2 -- . ':!docs'` 无输出，源码、锁文件及其他非文档输入一致，继续复用原 Windows x86_64 MSVC Release Editor，不重新编译。原候选与报告的 SHA-256 复算一致。
- 复跑 `python G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eddfd9d0/check.py` 退出 0，四帧尺寸、200 px 裁剪区和状态对账通过；原 Editor 回放退出码文件仍为 0。独立视觉走查仍交 task_939f11e9。
