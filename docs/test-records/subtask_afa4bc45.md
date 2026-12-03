# Rigidbody2D 插值共享夹具与逐帧对账

任务 `subtask_afa4bc45`，对应 [显示插值规格](../designs/rigidbody-2d-interpolation.md) §4～5 的 RI-01～06。

## 交付

- `assets/rigidbody-2d-interpolation/` 提供同一 Canvas2D 工程、v24 RON 场景、方向标记及侧车。九个稳定 ID 覆盖 Actor、Gate、独立 CCD 碰撞对、跟随相机、无刚体子节点、独立运动学子刚体和镜像仿射链。两种模式由宿主在物理启动前设置。
- `crates/me-scene/src/rigidbody_2d_interpolation_probe.rs` 注册共享 `run(host, output)`。实现 `ProbeHost::reset(mode)`、`app()`、`present()` 的宿主使用 `FIXTURE_PROJECT`／`FIXTURE_SCENE` 和 `Mode::interpolation()`，在物理初始同步之前设置 Actor 与运动学子刚体的枚举。`present()` 返回该次 `App::tick` 的实际画面输入。
- `crates/me-scene/src/rigidbody_2d_interpolation_probe/{cases,capture}.rs` 执行两种模式各 13 个会话。以物理逐步事件缓冲与真实 Rapier 位姿、Ray、睡眠、速度合并取证，核对导出的 Sprite 矩阵、相机中心、阻尼及像素边界。会话中的断言失败会保留已采样帧并继续独立会话。双方 `trace.json` 可用 `compare_authority(editor, player)` 对账。
- `crates/me-physics/src/world2d/report.rs` 提供定向探针运动控制。睡眠使用 Rapier 的实际睡眠入口，非连续位姿仍经原有权威提交或排队重置。`crates/me-scene/Cargo.toml` 和 `Cargo.lock` 增加现有工作区 JSON 与 BLAKE3 依赖。

## 快速检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `git diff --cached --check` | 暂存差异通过 | 0 |
| `rustfmt --edition 2024 --emit stdout crates/me-scene/src/rigidbody_2d_interpolation_probe.rs` | 共享模块与子模块语法解析通过，输出丢弃 | 0 |
| `python scripts/check-arch.py` | 25 个 crate 通过，33 条文件长度软警告 | 0 |
| `npm run check:asset-meta` | 71 件受支持资产通过，缺失、未跟踪和错误均为 0 | 0 |
| `git merge-tree --write-tree 488d444 4aa8f05` | 与核验时的父分支候选无冲突，树 `99737ce33073fc7781fef4067db429a6b897a34f` | 0 |
| `me-player --project tmp/docs-artifacts/rigidbody-2d-interpolation/fixture-f0-compat --headless-capture tmp/docs-artifacts/rigidbody-2d-interpolation/fixture-f0-compat/f0.png --frames 0 --width 320 --height 180` | 缓存 Debug Player 成功加载与正式夹具字节一致的源场景。零步捕获 320×180，508 个非背景像素 | 0 |
| `crew-build -- <共享 target/debug/me-cli.exe> cook tmp/docs-artifacts/rigidbody-2d-interpolation/fixture-cook-v24` | 源场景通过 Cook 预检，生成 1 个纹理缓存，实测 146 字节 | 0 |

离屏加载的场景 SHA-256 为 `5618ef594cd941792a372eee21807608308b1e39e86308b97c7a50f0d28d4c2f`，PNG SHA-256 为 `c7c4474c5cfff710832cf20516be6cb6fba06e8478a58ab37815847a8f441384`。缓存工具的源场景加载结果用于夹具预检，插值断言在同提交双端候选运行。

已逐字节比对离屏夹具、Cook 预检夹具与提交目录的五个文件。按工程、场景、场景侧车、方向标记、标记侧车顺序，将各相对路径、零字节和文件 SHA-256 原始摘要拼接后再做 SHA-256，结果为 `9136682c52726cb18d9984e008bc15bf74f15129f15f231705a4de5432d02db3`。

Cook 日志 `tmp/docs-artifacts/rigidbody-2d-interpolation/fixture-cook-v24.log` 的 SHA-256 为 `876ec8fde24e65b1498ca8d2646411d4cddbbc41517a6628840b5cd1a5ba8e46`。

## 待集成验证

- 当前子单基线缺少 `BodyDisplayPose2D`、`RigidBodyInterpolation2D` 与逐步事件 API。集成归档子单 `subtask_ecf99547`、物理子单 `subtask_0569c18f` 及宿主提取接线后运行 `cargo check -p me-scene --tests --message-format=short` 和 `cargo test -q -p me-scene interpolation_probe_`。
- 正式批次固定同一候选打包场景，并运行 Editor `--nographics --verify-rigidbody-2d-interpolation`、Player `--nographics --project <Cook 目录> --rigidbody-2d-interpolation-report`。任何断言不符由共享入口返回错误，CLI 记录非零。
- 报告目录 `tmp/docs-artifacts/rigidbody-2d-interpolation/`。给 Editor 和 Player 分配独立子目录，各自写 `trace.json`。报告包含五个夹具文件的 BLAKE3 与共同时间表指纹。QA 回执另记录 Cook 二进制、两端 EXE 与命令退出码。本次尚无双端运行判定。
