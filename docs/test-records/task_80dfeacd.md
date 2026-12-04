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
- 初版候选的 MSCENE53 往返保持启动快照和输出组。返工候选将这套布局迁至 MSCENE55，MSCENE53 读回按发布版布局冻结。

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

## 返工候选与定向验证

- 保留冲突处理提交 `2ec1ba9` 与平台同步提交 `1328903`。修复 MSCENE50 测试写入器的旧音源转换。MSCENE52 保留两种已知布局，MSCENE53 以发布主线的共享骨架与旧音源布局读取。新增混音写盘使用 MSCENE55，MSCENE54 预留给在途 Canvas SpriteSwap。
- `78eda96` 合入 `rewrite/v2` 的 `af5fca8`，同时保留 Player 粒子参数和脚本宿主的 Animator／物理查询。代码候选为 `1330cef39445b1804ff7ddca5346e7daa280fb6f`。针对 `af8fe2c` 和 `af5fca8` 执行 `git merge-tree --write-tree --name-only -X ignore-cr-at-eol <base> HEAD`，两次退出 0，合入树均为 `a73023989596bb84ccabb319d40f0cac6af3825b`。
- 变更覆盖 `crates/me-scene/src/format.rs` 与 `format/{binary.rs,legacy.rs,legacy/v50.rs,legacy/v52.rs,legacy/v52/tests.rs,legacy/v53.rs,audio_tests.rs,fixtures/audio_legacy_v51.ron}`。`crates/me-cli/src/sprite_normals/authored/shared_sprite_parts/tests.rs` 跟随当前格式版本。核对在途 Canvas 提交 `168320e` 已将 SpriteSwap 分配为 MSCENE54，并冻结旧 Button／Toggle 嵌套结构。Canvas 合流时须保留两侧兼容读取并验证 MSCENE54／55。

| 候选 `1330cef` 执行命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `cargo check -p me-player --locked --tests --message-format=short` | 编译检查通过，3 条既有离屏粒子验证模块未使用项警告 | 0 |
| `cargo test --locked -p me-scene --lib audio_scene_ -- --test-threads=1` | 8 通过、0 失败、340 过滤 | 0 |
| `cargo test --locked -p me-player --bin me-player cooked_startup_captures_twelve_production_steps -- --test-threads=1` | 1 通过、0 失败、53 过滤。12 步、9,600 帧、76,844 字节。切场景前后首帧为 0.25／0.32 和 0.50／0.10 | 0 |
| `cargo test --locked -q -p me-player --bin me-player args::tests -- --test-threads=1` | 16 通过、0 失败、38 过滤 | 0 |
| `cargo test --locked -q -p me-audio --lib mixer_runtime -- --test-threads=1` | 9 通过、0 失败、13 过滤，覆盖层级增益、静音及快照打断与完成行为 | 0 |

- 历史 RON 使用与 `556c58d` 同一 blob 的 `assets/audio-streaming-mvp/scenes/Main.mscene.ron`（SHA-256 `287ecde83779fc1cc1c5bafb7d849517145ac8603a778234aa5fc155c7c71a9f`）。保留 Music／Sfx／Ui 和监听器。首轮 7 通过、1 失败（退出 101），定位到 schema 19 读回时迁移器清除了已保存音频组件。`1330cef` 修复后复跑通过。附加兼容夹具校验 `Bgm → Music`、未填 bus 默认 `Sfx`，并映射内置组。
- 真实旧写入器的 `particles_3d_legacy_v51.bin` 与同期 RON 读回一致，BIN SHA-256 为 `89a4a0d6818f5c87164d79250946e5203577041942d120b3965227730b165bce`。真实旧 CLI 的 MSCENE52 粒子包验证通过，指纹见上节。MSCENE52 混音候选按冻结布局构造并验证启动快照、孤儿组 ID 和名称提示。MSCENE55 往返及事务撤销保留孤儿引用，运行时路由回退 Master。
- 原版 MSCENE53 由 `af5fca8423fb0a61023013ddc4941bc0e0907afa` 的 `audio_scene_authoring_and_restore_contract` 测试写入。单包定位编译退出 0，原版测试 1 通过、0 失败、340 过滤，退出 0。在原版测试清理临时文件前取出 BIN／RON，提交为 `crates/me-scene/src/format/fixtures/audio_released_v53.{bin,ron}`。BIN 为 4,208 字节，SHA-256 为 `483daae84b0f8fb2cf3239503adedd0f18e125cb564ebc339a394c07aaca2c06`。RON 原文件 SHA-256 为 `d65b615d3cbe946dfdce3ee2cb6ca3a6137e5e47317b13383f52f7fb8237737e`，提交的 RON 统一为 LF 后 SHA-256 为 `3d83a53d6deced1edf0bc2a9f4f1f276316e02c4ec80aee002780ff5912e056c`。原始取证命令为 `crew-build -- python -B tmp/docs-artifacts/task_80dfeacd/rework/historical53/produce.py`。
- 原始复测命令与结果位于 `tmp/docs-artifacts/task_80dfeacd/rework/final/`。`scene-audio.log` SHA-256 为 `36ed3e0444c5678b7d83c3e68cef491495ef1eded332f58a9a98232a7d329de4`，`player-capture.log` SHA-256 为 `d1c72893d948d3aca939e25bdb6eba5c101d4aee2d7ef3c77787df29dbae5e2`。

## 最终代码候选

`c30812d65a1bfb35e7688e4f710825185afa0921` 在 `1330cef` 上增加原版 MSCENE53 夹具与读回断言。原版 BIN 与同期 RON 读回对象相同，验证 Music、音量 0.375、音高 1.25、循环区间 600～1,200、监听器、无显式输出组和 Music 内置路由，场景初始快照为空。

| 指定命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `cargo check -p me-player --locked --tests --message-format=short` | 编译检查通过，3 条既有离屏验证模块未使用项警告 | 0 |
| `cargo test --locked -p me-scene --lib audio_scene_ -- --test-threads=1` | 9 通过、0 失败、340 过滤，包括原版 MSCENE53 写入器归档读回 | 0 |
| `cargo test --locked -p me-player --bin me-player cooked_startup_captures_twelve_production_steps -- --test-threads=1` | 1 通过、0 失败、53 过滤，保留 12 步 WAV 采样、脚本回调和切场景语音退役断言 | 0 |

- 复现命令为 `crew-build -- python -B tmp/docs-artifacts/task_80dfeacd/rework/fixture/verify.py player-check scene-audio player-capture`。同目录保留 `verified-head.txt`、退出码和原始日志。`scene-audio.log` SHA-256 为 `7a9e18202af13fba2988162bf091f30ac4ab7df4f67147bf027fdb91c00a496a`，`player-capture.log` SHA-256 为 `3724a426a88fcbc65d5a86aba41edf40e11e3c1b9cc9faf3b44afb171e9141b3`。
- 对 `af8fe2c` 和当时远端 `rewrite/v2` 的 `af5fca8` 重跑合入预检，两次退出 0，代码候选合入树均为 `39582865a68b2484757d4511df58f94236d3943c`。`git diff --check af5fca8` 退出 0。最终回执提交仅更新本分片。
- 技术验证已完成，供制作人复审后放行 `task_5513687f`。Editor 作者入口与回放由该任务接续，Release Cook、双端 MX-01～MX-08 和 Canvas 归档合流回归纳入后续批次。


## MSCENE54／55 发布布局与 MSCENE56 混音集成

- 基线为 `3f0f1ebbcae92658378d71a57f3f21d8de3c5d55`，保留 `8bdb32c` 及其旧档回执。合流提交 `e40ed47` 冻结 MSCENE54 SpriteSwap 与 MSCENE55 虚拟相机／Rig 的读取布局，由 MSCENE56 写入启动快照和显式混音分组。延续 MSCENE52 双布局读取与 MSCENE53 发布版读取。Player Single 场景切换沿用 `4e88172` 的混音重置接线。
- 样本及回归提交 `cdb66f24633e69a70b77fe37645962b8d5b96ec2`。`crates/me-scene/src/format/audio_tests.rs` 使用 `format/fixtures/audio_released_v54.{bin,ron}` 和 `audio_released_v55.{bin,ron}`。旧版的公开 RON 加载、BIN 保存及 RON 保存 API 由 `crew-build -- python -B tmp/docs-artifacts/task_80dfeacd/scene-archive/produce.py` 调用，两次写盘均退出 0。提交的 RON 统一为 LF，BIN 与原始输出逐字节相同。
- MSCENE54 写入器为 `35a0493`，BIN 9,480 字节，SHA-256 `acacdb513c4f9a9b738adcf19ae5ee4225c7439fdb73bc9d7a3144cc2b1639e4`。MSCENE55 写入器为 `1fd0024`，BIN 9,624 字节，SHA-256 `7b6b0478585b2bbe0bd04e7170e38f0c5a83b151883c3c1fc8f160220809ba5a`。原始样本和写入日志位于 `tmp/docs-artifacts/task_80dfeacd/scene-archive/`。
- `crates/me-player/src/audio_capture/tests.rs` 保留 12 步 WAV 检查，并通过已 Cook 场景清单和 Player Single 切换入口检查旧语音退役、启动快照和新场景首帧采样。
- 首轮四条定向命令均退出 101，原始日志位于 `tmp/docs-artifacts/task_80dfeacd/scene-archive/first-candidate/`。候选 `a6a0ad05d03d017762a7705ef856b24612e410c1` 修正 `crates/me-script/src/host_api/staging.rs` 的布尔返回和 `crates/me-scene/src/format/legacy/v53.rs` 的冻结音源导入。
- 第二轮四条定向命令退出 101，定位到脚本音频适配器返回 `()`。提交 `3efc4521a41d90c3f2d925cb4e272e5bae6fcd29` 保留语句分支，激活差异仍由 `Active` 分支报告。第二轮日志位于 `tmp/docs-artifacts/task_80dfeacd/scene-archive/second-candidate/`。
- 第三轮的 Player 编译、10 项场景定向和 1 项 Player 采样均退出 0。Editor 退出 101，缺少嵌套 Prefab 回放夹具的 `audio_startup_snapshot` 默认字段。该修复随 `406a21d` 纳入当前候选。第三轮日志位于 `tmp/docs-artifacts/task_80dfeacd/scene-archive/pre-baseline/`。
- 接续 `406a21d4afc9e0463349f92b4c859afe94a4c15` 时，与主线新合入的 `task_d3e5421e` 重叠。采用主线 MSCENE54／55 冻结读布局和 MSCENE56 写版本，保留 MSCENE52 双布局校验、历史 RON 音频字段及归档回归。Player Single 在替换场景并安装脚本前重置启动快照，重挂载由新场景就绪回调处理。


### 最新候选复验

验证候选为 `a2c96239b57b10d2dd2c9814d2640fc51d6e4e59`，基线为 `406a21d64afc9e0463349f92b4c859afe94a4c15`。所有命令复用受管共享 target，Player 运行定向用例使用无设备后端。

| 执行命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `cargo check -p me-editor --locked --message-format=short` | 编译通过，2 条未使用项警告 | 0 |
| `cargo check -p me-player --locked --tests --message-format=short` | 编译通过，3 条共享离屏验证代码的未使用项警告 | 0 |
| `cargo test --locked -q -p me-scene --lib audio_scene_ -- --test-threads=1` | 10 通过、0 失败、346 过滤。旧 RON 的 Music／Sfx／Ui、Bgm 别名及省略 bus 时的 Sfx 默认值通过。MSCENE51／52／53、MSCENE54 SpriteSwap、MSCENE55 相机和 Rig 均成功读回。MSCENE56 往返保留上述组件、启动快照、孤儿混音组 ID 和名称提示，运行时解析回退 Master | 0 |
| `cargo test --locked -q -p me-player --bin me-player cooked_startup_captures_twelve_production_steps -- --test-threads=1` | 1 通过、0 失败、53 过滤。48 kHz 双声道 Float32 WAV 共 12 步、9,600 帧、76,844 字节。初始首帧 0.25／0.32，经 Single 切换后旧语音清零，快照为 CombatFocus，下一步 800 帧首样本 0.50／0.10，容差 1e-5，脚本回调断言通过 | 0 |
| `git merge-tree --write-tree origin/rewrite/v2 a2c9623` | 合入树 `bd4e48639be9e2fb307b421017eb66ab3e9dff52`，无冲突 | 0 |
| `git diff --check origin/rewrite/v2 a2c9623` | 通过 | 0 |

- 复现命令为 `crew-build -- python -B tmp/docs-artifacts/task_80dfeacd/scene-archive/verify-final.py editor-check player-check scene-audio player-capture`。原始命令日志、退出码和测试 SHA 位于 `tmp/docs-artifacts/task_80dfeacd/scene-archive/final/`。场景日志 SHA-256 为 `227b02a3a9dcec2716158b809d654176642b1086f95c5eefbd8d29289c72faee`，Player 采样日志 SHA-256 为 `b551844b3973547c72fc6411e35f5209d838653f5fc3dadfa794d178629bb5d3`。
- 本单放行条件已满足，`task_5513687f` 可接续 Editor 作者入口和无头回放。Release 双端 MX-01～MX-08 纳入下游批次。
