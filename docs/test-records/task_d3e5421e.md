# task_d3e5421e · 共享音频混音运行时、场景迁移与 Player 捕获

## 合入范围

- 工程配置与 Cook 基线为 `89da3e82`。运行时 `79e46aa`、场景归档 `8a94cca5`、脚本事务 `23879717`、Player 捕获 `eface925` 均已合入任务分支。
- `crates/me-audio/src/` 实现 Kira 层级轨、逐样本快照增益与静音、源路由交叉淡化、孤儿回退和无设备推进。`crates/me-scene/src/audio.rs` 与 `crates/me-scene/src/format/` 持久化稳定路由与场景初始快照，读取 MSCENE51 和更早二进制归档。
- `crates/me-script/src/host_api/audio_mixer.rs`、`host_api.js`、`sdk_behavior.d.ts` 与 `crates/me-scene/src/script_host.rs` 接入 QuickJS 音频事务。`crates/me-player/src/audio_capture.rs`、`audio_session.rs`、`args.rs`、`main.rs` 接入无窗口主总线 WAV 输出，使用 60 Hz 固定步。
- 合流修复 `818ebde` 补齐共享运行时的快照名称／ID 查找与场景脚本接线，恢复早期归档生产读回校验的序列化能力，并在 `crates/me-editor/src/editor_audio_host.rs` 编辑既有音源时保留当前输出组。
- `a5ebfb5` 补齐 v42 RON 测试夹具使用的旧音源反序列化派生。

## 验证记录

| 范围与命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| 首次合流 `cargo check -p me-player --locked --tests --message-format=short` | 旧归档序列化约束及脚本宿主的快照查找接口报错，已提交修复 | 1 |
| `cargo check -q -p me-player --locked --tests --message-format=short` | 合流修复后通过，包含 Player 定向用例编译与音频、脚本、场景依赖检查，3 条未使用项警告 | 0 |
| 首次 `cargo check -q -p me-editor --locked --message-format=short` | 共享缓存中 `xml-rs`、`windows-sys` 的依赖文件输出目录缺失 | 1 |
| 重试 `cargo check -q -p me-editor --locked --message-format=short` | 通过，1 条未使用字段警告 | 0 |
| 首次 `cargo test --locked -q -p me-scene --lib audio_scene_ -- --test-threads=1` | v42 RON 测试夹具缺少旧音源的 Serde 反序列化派生，已补测试专用派生 | 1 |
| 第一次重试场景用例 | 编译链接到缺少 `ScriptAudioCommand` 与新宿主接口的 `me-script` 依赖元数据，当前源码已导出对应接口。再次触发当前工作树的脚本依赖编译 | 1 |
| 第二次重试场景用例 | 3 通过、0 失败、321 过滤。覆盖音源作者事务、MSCENE51 与旧 RON 迁移、真实宿主对脚本音频操作的提交与回滚 | 0 |
| 首次 `cargo test --locked -q -p me-player --bin me-player cooked_startup_captures_twelve_production_steps -- --test-threads=1` | 共享缓存输出目录和元数据缺失，`futures-core`、`cc`、`glam` 编译未完成，用例未运行 | 1 |
| 重试 Player 采样用例 | 1 通过、0 失败、51 过滤。WAV 为 48 kHz 双声道 Float32，12 步 9,600 帧、76,844 字节。默认快照首帧为 `0.25 / 0.32`，切场景后覆盖快照首帧为 `0.50 / 0.10`，容差 `1e-5`。脚本回调和旧语音退役断言通过 | 0 |
| `python scripts/check-arch.py` | 检查 25 个 crate，通过，38 条文件长度软限提示 | 0 |
| `git diff --check origin/rewrite/v2...HEAD` | 合流差异检查通过 | 0 |
| `git diff --cached --check` | 接线修复暂存差异检查通过 | 0 |
| 提交钩子的资产与 sidecar 检查 | 77 项资产，缺失、未跟踪、错误各 0 | 0 |

复用子单已执行的验证回执。运行时 `cargo test -p me-audio --lib -q` 通过 22 项，覆盖旧总线、层级静音及独奏、三曲线、快照打断和仲裁、在播流式改绑、孤儿恢复及 800 帧步长。QuickJS `cargo test -q -p me-script --lib audio_api_ -- --test-threads=1` 通过 2 项。两条命令的退出码均为 0。

## 后续验证与本地产物

QA 冻结候选后按 `docs/designs/audio-mixer-snapshots.md` §4.3 执行 Release、真实 Cook 打包和 Editor／Player 主总线 MX-01～MX-08 独立采样对账。实际物理声卡热拔出未验证，软件回退由运行时子单的无设备模拟覆盖。

Player 定向用例使用 `tmp/docs-artifacts/.mengine-stage-*` 存放临时工程和 WAV，由临时目录守卫清理。批次原始证据留在 `tmp/docs-artifacts/testing-batches/audio-mixer-snapshots/`。

## rewrite/v2 冲突整合

- 合入基线 `2791561`，处理 Player 参数与会话启动、场景归档以及脚本热重载和物理查询共 21 处文件冲突。
- 合并后的二进制写入 `MSCENE56`。读取兼容基线 `MSCENE52`–`MSCENE55` 及音频分支的 `MSCENE52`。嵌套预制体的编辑器验证夹具补上场景启动快照的默认值。
- `cargo check -q -p me-player --locked --tests --message-format=short` 退出码 0，有 3 条未使用项警告。暂存 Rust 文件语法解析和 `git diff --cached --check -- crates` 通过。全量暂存空白检查仍报告基线带入的 `docs/test-records/subtask_6288fbd9.md:11` 末尾空行。
- `cargo test --locked -q -p me-scene --lib mscene5 -- --test-threads=1` 首轮退出码 1，测试未启动。已补齐基线 MSCENE50 测试编码器的旧音源转换。首轮还报告共享缓存中的 `me-script` 元数据缺少当前源码已有的音频宿主导出。
- 合并后全量构建与双端验收仍按此前 QA 批次执行。

## 基线 3f0f1eb 再合流

- 上轮 21 文件冲突的合并提交为 `4bcbaf7`。本轮在同一工作树继续合入 `rewrite/v2` 的 `3f0f1eb`，解决 Player 的场景解析和音频会话，以及 QuickJS 场景接口与混音事务共 7 个文件的冲突。
- Player 场景切换保留清单寻址和旧场景角色判定。切换时退役旧音源和卸载旧文件，在启动脚本回调前应用新场景快照或工程场景加载策略，并挂载新场景音源。QuickJS 同时保留 `ME.audio` / `ctx.audio`、场景 API 和 `me` 别名。
- 首次 `cargo check -q -p me-player --locked --tests --message-format=short` 退出码 1，自动合入的 `crates/me-scene/Cargo.toml` 有重复的 `me-project` 依赖。已删除重复项，两份暂存 Cargo 清单解析、`node --check crates/me-script/src/host_api.js` 和受影响三个 Rust 包的暂存差异检查随后通过。
- 受管验证候选 `50dc622a17f68119c371f255bc7a19862885a558`。重试 `cargo check -q -p me-player --locked --tests --message-format=short` 退出码 0，有 3 条未使用项警告。
- `cargo test --locked -q -p me-player --bin me-player args::tests:: -- --test-threads=1` 退出码 0，16 通过、0 失败、38 过滤，包含 `headless_audio_capture_selects_audio_only_mode` 和 `particles_3d_report_requires_a_distinct_json_and_normal_headless_schedule`。
- Node 执行真实 JavaScript 桥接工厂，5 项断言通过，覆盖音频与场景方法共存、参数转发及 Web 音频入口门控。参数单测和桥接检查仅产生终端回执。
- 合流前场景迁移、脚本事务和 12 步 WAV 采样沿用上文回执。Release 与双端采样仍归 QA 批次。Player 定向门禁已通过，可按现有依赖放行 `task_cb208f35`。
