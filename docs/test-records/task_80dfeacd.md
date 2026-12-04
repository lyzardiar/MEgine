# task_80dfeacd · 音频混音合流与旧档读回

## 合入内容

- 基线 `e289dba` 合入 `4562b39`，合入提交 `b5f75c1`。任务代码及夹具验证点为 `c7f5660`。
- `crates/me-audio/src/` 接入 Kira 层级混音、逐样本增益与静音、快照过渡和无设备推进。`crates/me-script/src/{host_api,runtime_api.rs}` 和 `crates/me-scene/src/script_host.rs` 接入脚本音频操作的提交与回滚。
- `crates/me-player/src/{args.rs,main.rs,audio_capture.rs,audio_session.rs}` 接入无头 WAV 捕获、Cooked 场景启动与切场景音频重置。保留 3D 粒子报告和 2D 粒子限制参数。
- `crates/me-scene/src/format/{binary.rs,legacy/v52.rs,legacy/v52/tests.rs,audio_tests.rs}` 新写 MSCENE53。两个旧 MSCENE52 根布局分别为普通场景根和含 `audio_startup_snapshot` 的场景根，实体都有 3D 粒子字段，音源分别采用旧 bus 布局和带 `output_group` 的布局。旧档先作 rkyv 校验并检查根版本，再升级至当前场景对象。若两套布局均通过且得到不同记录，返回歧义错误并提示从源场景重新 Cook，避免错误解释历史数据。

## 读回结果

- 历史 RON：`Bgm` 读为 `Music` 且输出组为 `None`。未指定 bus 的音源默认 `Sfx`，没有显式输出组时按旧 bus 映射到内置分组。
- MSCENE51：保留旧 Music 音源的音量、音高、循环区间、优先级和空间参数，场景初始快照及显式输出组均为 `None`。读档保持原文件内容和修改时间。
- MSCENE52 粒子版：从旧 CLI Windows 归档取出的 `FixedStep.mscene.bin` 可读回。实体 1010／1020 的发射器容量均为 2，循环值分别为 `false`／`true`。带旧 Music 音源及父子关系的冻结布局也通过读回。
- MSCENE52 混音版：按 `4562b39` 的 rkyv 根和实体布局序列化的测试归档可读回，覆盖场景初始快照有值和空值。孤儿分组 UUID 和名称提示保留，运行时解析回退 `Master`。
- MSCENE53：RON／二进制往返保持启动快照和输出组；恢复场景、事务撤销与重抓快照保留作者引用。

## 定向验证

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `cargo check -p me-player --locked --tests --message-format=short` | 复测通过。3 条来自共享 Editor 验证代码的未使用项警告 | 0 |
| `cargo test --locked -q -p me-scene --lib audio_scene_ -- --test-threads=1` | 6 通过、0 失败、327 过滤。覆盖旧格式、作者路由、脚本事务及归档兼容 | 0 |
| `cargo test --locked -q -p me-player --bin me-player cooked_startup_captures_twelve_production_steps -- --test-threads=1` | 1 通过、0 失败、52 过滤。48 kHz 双声道 Float32 WAV 共 9,600 帧、76,844 字节。起始首帧 0.25／0.32，切场景后首帧 0.50／0.10，容差 1e-5。12 次脚本回调及旧语音退役断言通过 | 0 |
| `cargo test --locked -q -p me-scene --lib format::particle_3d_tests -- --test-threads=1` | 5 通过、0 失败、328 过滤。含旧 RON 与原 MSCENE51 数据、3D 字段往返和快照隔离 | 0 |
| `cargo test --locked -q -p me-player --bin me-player args::tests -- --test-threads=1` | 16 通过、0 失败、37 过滤。含音频专用捕获和 3D 粒子报告的参数约束 | 0 |
| `cargo test --locked -q -p me-audio --lib -- --test-threads=1` | 22 通过、0 失败。三级分组合成实测首样本 0.30／0.20，父组静音产生正零并保留子组状态。快照打断从当前输出继续，覆盖三条曲线、无效请求仲裁及单组手动解绑 | 0 |
| `git diff --check e289dba HEAD` | 通过 | 0 |

首次 Player 编译、未保护的首次 Player 捕获测试均退出 101，命中共享缓存中缺少音频宿主接口的 `me-script` 元数据。经 `crew-build -- python -B tmp/docs-artifacts/task_80dfeacd/verify.py` 在受管队列内刷新 `me-audio`、`me-script`、`me-scene` 的入口时间戳后通过，沿用主工作区共享 Debug 缓存。原始失败日志为 `player-check.log`、`player-capture.log`，受管复测使用 `verified-*.log`。

后续批次按规格 §4.3 验证 Release Cook 和 Editor／Player 的 MX-01～MX-08 双端采样。本任务使用无设备路径，物理声卡热拔出留待具备硬件的验收环境。

## 本地产物

- 本任务日志、退出码及复现脚本位于 `tmp/docs-artifacts/task_80dfeacd/`。场景定向日志 `verified-scene-audio.log` SHA-256 为 `9f02420b8aea5dc9740e36729c8b5f1505e51c1cdcb7e1e49eb415424bbfb363`，Player 捕获日志 `verified-player-capture.log` SHA-256 为 `f9136cfce5aca66faa07bee3ff20ac5a8871d1747c5200d0f889d9797f1b7a93`。
- 从保留的旧 CLI 对 `assets/particles-3d/` 临时副本运行 `me-cli build <project> --target windows --out <dir>`，退出 0，得到 6 份 MSCENE52。本单固定读档夹具为 `crates/me-scene/src/format/fixtures/particles_3d_legacy_v52.bin`，来源为 `particle-archived/assets/scenes/FixedStep.mscene.bin`。夹具 SHA-256 为 `80af6f81f37cd794c76ec3dd226795fd93e16a791a1c12741b09c11c3e5e940f`，旧 CLI 指纹见 `baseline-cli.sha256`。
- 旧工具导出的其余 5 个归档仅核对文件头。混音候选原 Player 测试的临时包随测试清理，本任务用原写入布局重建该输入。

## af8fe2c 返工候选

- 保留冲突处理提交 `2ec1ba9` 与平台同步提交 `1328903`。修复 MSCENE50 测试写入器的旧音源转换。MSCENE52 保留两种已知布局，MSCENE53 以发布主线的共享骨架与旧音源布局读取。新增混音写盘使用 MSCENE55，MSCENE54 预留给在途 Canvas SpriteSwap。
- 变更覆盖 `crates/me-scene/src/format.rs` 与 `format/{binary.rs,legacy.rs,legacy/v50.rs,legacy/v52.rs,legacy/v52/tests.rs,legacy/v53.rs,audio_tests.rs,fixtures/audio_legacy_v51.ron}`。`crates/me-cli/src/sprite_normals/authored/shared_sprite_parts/tests.rs` 跟随当前格式版本。
- 本候选待执行三条指定定向命令及混音边界验证，随后补记结果。无头取证输出位于 `tmp/docs-artifacts/task_80dfeacd/rework/`。
