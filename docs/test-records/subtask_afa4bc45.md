# Rigidbody2D 插值共享夹具与逐帧对账

任务 `subtask_afa4bc45`，对应 [显示插值规格](../designs/rigidbody-2d-interpolation.md) §4～5 的 RI-01～06。

## 交付

- `assets/rigidbody-2d-interpolation/` 提供同一 Canvas2D 工程、场景、方向标记及侧车。九个稳定 ID 覆盖 Actor、Gate、独立 CCD 碰撞对、跟随相机、无刚体子节点、独立运动学子刚体和镜像仿射链。
- `crates/me-scene/src/rigidbody_2d_interpolation_probe.rs` 注册共享 `run(host, output)`。实现 `ProbeHost::reset(mode)`、`app()`、`present()` 的宿主使用 `FIXTURE_PROJECT`／`FIXTURE_SCENE` 和 `Mode::interpolation()`，在物理初始同步之前设置 Actor 与运动学子刚体的枚举。`present()` 返回该次 `App::tick` 的实际画面输入。
- `crates/me-scene/src/rigidbody_2d_interpolation_probe/{cases,capture}.rs` 执行两种模式各 13 个会话。以物理逐步事件缓冲与真实 Rapier 位姿、Ray、睡眠、速度合并取证，核对导出的 Sprite 矩阵、相机中心、阻尼及像素边界。双方 `trace.json` 可用 `compare_authority(editor, player)` 对账。
- `crates/me-physics/src/world2d/report.rs` 提供定向探针运动控制。睡眠使用 Rapier 的实际睡眠入口，非连续位姿仍经原有权威提交或排队重置。`crates/me-scene/Cargo.toml` 和 `Cargo.lock` 增加现有工作区 JSON 与 BLAKE3 依赖。

## 快速检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `git diff --cached --check` | 暂存差异通过 | 0 |
| `rustfmt --edition 2024 --emit stdout crates/me-scene/src/rigidbody_2d_interpolation_probe.rs` | 共享模块与子模块语法解析通过，输出丢弃 | 0 |
| `python scripts/check-arch.py` | 25 个 crate 通过，33 条文件长度软警告 | 0 |
| `npm run check:asset-meta` | 71 件受支持资产通过，缺失、未跟踪和错误均为 0 | 0 |

## 待集成验证

- 当前子单基线缺少 `BodyDisplayPose2D`、`RigidBodyInterpolation2D` 与逐步事件 API。集成归档子单 `subtask_ecf99547`、物理子单 `subtask_0569c18f` 及宿主提取接线后运行 `cargo check -p me-scene --tests --message-format=short` 和 `cargo test -q -p me-scene interpolation_probe_`。
- 已提交夹具 Cook 预检。正式批次用同一候选 Cook 场景并运行 Editor `--nographics --verify-rigidbody-2d-interpolation`、Player `--nographics --project <Cook 目录> --rigidbody-2d-interpolation-report`。任何断言不符由共享入口返回错误，CLI 记录非零。
- 报告目录 `tmp/docs-artifacts/rigidbody-2d-interpolation/`。给 Editor 和 Player 分配独立子目录，各自写 `trace.json`。报告包含五个夹具文件的 BLAKE3 与共同时间表指纹。QA 回执另记录 Cook 二进制、两端 EXE 与命令退出码。本次尚无双端运行判定。
