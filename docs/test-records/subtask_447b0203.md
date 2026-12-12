# subtask_447b0203 · PT2-06 关闭路径与旧档回归

## 候选与范围

冻结候选 `2c8ab23f6dd9ed0f4518edd4562c1b987aae4130`，Release `x86_64-pc-windows-msvc`，登记 `G:/work/github/MEgine/tmp/shared-release-candidates/2c8ab23/candidate.json`。Editor SHA-256 `dd505448fd45ed26db873883158d41e5b547038391e5999916b1db10e012deae`；Player `5713d0614d7f7f8aee012f072b656aa52c3857e564b3aa39c4953dd34106c525`。无头 Vulkan，AMD Radeon RX 6800 XT。证据在本工作树 `tmp/docs-artifacts/subtask_447b0203/`，不提交原始文件。

## 实测

- 复用父单 `G:/work/github/MEgine/tmp/docs-artifacts/task_19172c0d/editor-ue/summary.json` 与 `editor-ue-retry.log`：5 项通过、0 失败。控件回放覆盖有尾 F3 后关闭清除、关闭后 F3 一个 Quad 和零色带段、Undo／Redo、启用和关闭档的 RON／BIN 保存重开 Ready F0。实现断言见 `crates/me-editor/src/headless_particles_2d/narrow/pt2/author.rs:125`、`:153`。不代表旧档全部逐帧通过。
- 使用父单 Alpha 夹具构造缺字段和 `trails: None` 两个 RON 副本，均为 schema 79，seed 7，含两个 Burst。`python tmp/docs-artifacts/subtask_447b0203/replay.py` 退出 0，但其中 16 次 Player Frame Debugger 子进程退出 1：传入的 `--replay-step` 超出该无输入回放的 0..=1。日志保留。`python tmp/docs-artifacts/subtask_447b0203/retry.py` 退出 0，重跑 20 次 Player 子进程全部退出 0；10 帧的缺字段／显式关闭两端图像共 40 张，RGBA 全帧最大差 0，见 `retry-summary.json`。两个源文件运行前后 SHA-256 不变。
- `python tmp/docs-artifacts/subtask_447b0203/report.py` 退出 0，缺字段及显式关闭两组的 Editor／Player F0～F9 JSON 报告逐字段一致，两组之间也一致。报告包含粒子状态、Quad 和碰撞等事件；两组每帧 Quad 数依次为 0、1、2、2、2、2、2、2、2、1。`missing/player-1-debug/report.ron` 的 F1 流有一个 Quad。该报告未覆盖所有帧的 GPU 上传和纹理键，不能据此声明全部零上传。
- 真实旧 BIN `crates/me-scene/src/format/fixtures/particle-trails-v72.bin` SHA-256 `caebea35a4c824bacf9a90d050ca878c39d4a980fc37cf78e4244f4ff6e6bcd6`。`archive-replay.py` 初次 Editor 成功，Player 退出 1，提示缺少脚本 GUID `7dda0a25-d8ee-533d-9dc2-c802b737a4e4`。从 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_9d523f9e/v72-writer/replay/project/assets/scripts/` 复制脚本和 sidecar 后，`report.py` 中 BIN Player 退出 0；相同项目重跑 Editor `--nographics --verify-particles-2d-subemitters ... --frames 9 --headless-capture ...` 退出 0。双端 F0～F9 状态、事件、Quad JSON 逐字段相同，F9 全帧 RGBA 相同；原 BIN 与副本 SHA-256 一致。完整命令见各 `*.log`。该 BIN 是预热复合场景，不是上述两 Burst 的 RON，不可直接比较两者。
- 把缺字段副本 schema 改为 72，在候选 `d71eb17` 与本候选分别运行 Editor 和 Player 至 F9，四次退出 0。两个 Editor 的 F0～F9 报告逐字段一致；同端新旧 F9 全帧 RGBA 一致。见 `old-*`、`current72-*`。这是构造旧 RON 的对照，不是原始旧版本保存的 RON。
- `cargo test --locked -q --config 'profile.dev.package.me-vfx.codegen-units=127' -p me-scene --lib particle_trails_legacy_archives_stay_read_only_until_explicit_save` 退出 0，1 通过、0 失败，524 项过滤。测试在当前源码 HEAD `fcd113075102fa2cfb55d39aae80ff267cd82305` 执行，并非冻结二进制。覆盖生成的旧 RON、v72 BIN 只读字节和 sidecar、显式保存并重开、GUID 不变。日志 `legacy-test.log`；夹具和断言见 `crates/me-scene/src/format/particle_2d_tests/trails.rs:47`。

## 未通过验收的覆盖缺口

- 缺字段 RON／显式 None 与真实 v72 BIN 不是同一场景；尚无同源三档和合入前双端 F0～F9 像素、纹理键、GPU 拖尾上传及绘制流完整对照。真实 v72 BIN 当前只比较 F9 像素；合入前 RON 只比较 F9 像素。零拖尾点和零色带提交尚未逐帧实测。
- 父单关闭回放验证 F3 清尾、重播及撤销，但未证明关闭后 Stop／恢复预览的全部路径；旧档在真实 Editor 中保存重开后的 GUID 和重播尚未用冻结候选实测。需补充同源旧档及逐帧探针。不能把本记录判为 PT2-06／PT2-U05 全通过。
