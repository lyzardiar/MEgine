# task_30de43f9 2D 浮力效应器

规格基线 `4ba8857`。实现依据 [固定步、归档与 Cook](../designs/buoyancy-effector-2d.md) 和 [Inspector 与液面辅助线](../designs/buoyancy-effector-2d-ue.md)。`85ec074` 解决 54 个合入预检冲突，`0b7ae64` 将 `rewrite/v2` 更新至 `84ec4b3`。随后合入 `6d5ad33`、`5a6fba1`、`00df1a5`、`201f62f` 和 `4dbf631`。合入保留自适应平铺的新增回放断言，由 `controls_ctx::finish_text_focus_on_press` 处理自适应平铺、浮力和 Animator 的点击焦点。3D 导航链接及相机多边形约束已接入同一场景归档。

## 变更范围

| 范围 | 路径与行为 |
| --- | --- |
| 共享固定步 | `crates/me-physics/src/buoyancy_effector2d.rs`、`world2d/buoyancy_effector*`、`world2d/step.rs`。按液体半平面求圆和旋转盒的浸没面积与形心，按刚体聚合浮力、力矩与阻尼。诊断按固定步采样。 |
| 归档与 Cook | `crates/me-scene/src/format*`、`canvas_transaction.rs`、`prefab_diff*`。`d4bf6bb` 写入 `MSCENE74`。合入自适应平铺、3D 导航链接、相机多边形约束及 2D 粒子速度限制后，写入 schema 78／`MSCENE78`，支持在同一个实体归档这些组件和浮力。`legacy/v73.rs` 读取 `MSCENE73`、`MSCENE76`、`MSCENE77` 各两种布局和 `MSCENE74`、`MSCENE75` 各三种布局。`legacy/v72.rs` 保留 `MSCENE72` 读入。归档保留组件存在性、作者字段和 Prefab 覆盖。`crates/me-cli/tests/buoyancy_effector_cook.rs` 走生产 Cook。 |
| Inspector 与 Scene | `crates/me-editor/src/physics_2d*`、`controls.rs`、`keyboard.rs`、`scene_document.rs`、`scene_ops.rs`、`scene_2d_gizmo_input.rs`、`inspector_prefab_fields.rs`、`viewport_tabs.rs`。支持添加、键盘、诊断、撤销重做。Scene 单独绘制水平液面与液体侧刻线。 |
| 双端验证入口 | `crates/me-editor/src/headless_buoyancy_effector_2d.rs`、`crates/me-player/src/buoyancy_effector_2d_replay.rs`、`crates/me-scene/src/buoyancy_effector_2d_probe.rs` 和 `assets/physics-2d-buoyancy/`。按稳定 ID 查找夹具并报告首步与作者行为。 |

## 本次检查

| 命令 | 范围 | 结果 |
| --- | --- | --- |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` | 本任务改动的 92 个 Rust 文件 | 退出 `0` |
| `npm run check:asset-meta` | 暂存区支持的资产和 `.meta` 配对 | 退出 `0`，错误 `0` |
| `git diff --cached --check` | 提交差异的空白错误 | 退出 `0` |
| `git diff --cached --name-status -- docs` | 文档暂存范围 | 退出 `0`，仅新增本记录 |
| `git commit` 的架构与资产门禁 | 提交候选 `5566cc3` | 退出 `0`，架构检查覆盖 26 个包，有 56 项软门槛提示 |
| `git commit` 的架构与资产门禁 | 更新基线后的 `5f6ca0d` | 首次退出 `1`，`main.rs` 和 `controls.rs` 超行数硬门槛。将早期物理验证分派移入 `headless.rs`，将点击焦点处理移入 `controls_ctx.rs`。复跑退出 `0`，架构检查覆盖 26 个包，资产错误 `0`。日志为 `tmp/docs-artifacts/task_30de43f9/merge-commit.log`。 |
| `cargo check --locked -p me-editor --message-format=short` | 首轮 Editor 与共享归档类型检查 | 外层命令退出 `1`，队列记录 Cargo 退出 `101`。复用的 `me-physics` 元数据缺少浮力接口（`E0432`、`E0433`、`E0599`）。 |
| `cargo check -p me-editor --message-format=short` | `85ec074` 合入轮原排队会话 `93302` | 仅追回排队输出。原进程已退出，队列 `91928-57461-6c17244b-7504-4c6e-a2bb-2974d7c18093` 仍为 `queued`，无退出码。证据见 `tmp/docs-artifacts/task_30de43f9/editor-85ec074-queue.log`。 |
| `cargo check --locked -p me-editor --message-format=short --config profile.dev.package.me-physics.debug=1` | 在共享 `target/` 重建 `me-physics` 检查元数据后复查 Editor | Cargo 退出 `101`，已编过 `me-physics` 和 `me-scene`。`physics_2d/buoyancy_effector/verification.rs:241` 误用 `BodyKind::Kinematic`，触发 `E0599`。已改用 `BodyKind::KinematicPosition`。失败日志为 `tmp/docs-artifacts/task_30de43f9/editor-check.log`。 |
| `cargo check --locked -p me-editor --message-format=short --config profile.dev.package.me-physics.debug=1` | 修正枚举后并入自适应平铺 | Cargo 退出 `101`。`scene_sprite_adaptive.rs:10` 的 `Resource` 派生缺少 `bevy_ecs` 导入，`headless_sprite_normal_2d/capture.rs:132` 调用了不存在的 `trace`。合入修复补导入并调用同文件已用的 `game_draw_report`。失败日志为 `tmp/docs-artifacts/task_30de43f9/editor-check-fixed.log`。 |
| `cargo check --locked -p me-editor --message-format=short --config profile.dev.package.me-physics.debug=1` | 候选 `30b11e0` 的 Editor 与共享归档类型检查 | 退出 `0`，Editor 有 4 项编译警告。日志为 `tmp/docs-artifacts/task_30de43f9/editor-check-merged.log`，SHA-256 为 `94543433C4A5F4ABF50692C943B1DC81898670CF4B11D17DD21674986E80A57C`。 |
| `cargo check --locked -p me-player --message-format=short` | Player 与共享归档类型检查 | 候选 `5566cc3` 退出 `0` |
| `cargo test --locked -q -p me-physics --lib buoyancy_effector` | `BE2-01`～`BE2-06` 定向用例 | 候选 `5566cc3` 退出 `0`，6 项通过、0 项失败、190 项过滤。用 `git diff --exit-code 5566cc3 HEAD -- crates/me-physics/src/buoyancy_effector2d.rs 'crates/me-physics/src/world2d/buoyancy_effector*' crates/me-physics/src/world2d/step.rs` 核对当前候选的对应求解、测试与接线源码，退出 `0`。 |
| `cargo test --locked -q -p me-scene --lib buoyancy_effector_archive_tests` | 首轮 `BE2-07` 归档与 Prefab | 外层命令退出 `1`，队列记录 Cargo 退出 `101`。共享 `target/debug/build` 中依赖输出路径缺失（Windows `os error 3`），用例未启动。前次重试的队列进程已退出，未留下测试结果。 |
| `cargo test --locked -q -p me-scene --lib buoyancy_effector_archive_tests` | 候选 `d4bf6bb` 复验 `BE2-07`、`MSCENE74` 写入和两种 `MSCENE73` 读入 | 退出 `0`，6 项通过、0 项失败、469 项过滤。验证同一实体同时保存 Sprite Shape 和浮力，分别读入两种历史布局，并覆盖 `MSCENE72`、RON、字段规范化、事务和 Prefab。日志为 `tmp/docs-artifacts/task_30de43f9/scene-archive.log`，SHA-256 为 `CD3362E2C2CB5573C4F80B826BC22BDD80AA9CBB09673C5E1859AA60FA87A68B`。 |
| `cargo test --locked -q -p me-scene --lib buoyancy_effector_archive_tests` | 自适应平铺合入后首次归档复验 | 退出 `101`。旧 `v42` RON 测试夹具缺少 `LegacySpriteRenderer` 的 Serde 读入实现（`E0277`）。补充测试专用实现，复用当前 Sprite Renderer RON 字段默认值并转换到旧结构。失败日志为 `tmp/docs-artifacts/task_30de43f9/scene-archive-merged.log`。 |
| `cargo test --locked -q -p me-scene --lib buoyancy_effector_archive_tests` | 候选 `30b11e0` 的默认测试配置 | 退出 `101`，用例未启动。共享缓存使用的 `me-physics`、`me-anim` 和 `me-script` 依赖产物缺少源码中已有的浮力、覆盖层及脚本命令接口。失败日志为 `tmp/docs-artifacts/task_30de43f9/scene-archive-final.log`。 |
| `cargo test --locked -q -p me-scene --lib --message-format=short --config profile.test.package.me-physics.debug=1 --config profile.test.package.me-anim.debug=1 --config profile.test.package.me-script.debug=1 buoyancy_effector_archive_tests` | 候选 `8a57f29` 在共享缓存局部重编译后复验 | 退出 `0`，9 项通过、0 项失败、495 项过滤。覆盖 `MSCENE76` 同实体往返，`MSCENE73` 至 `MSCENE75` 各两种布局，以及旧档、RON、事务和 Prefab。日志为 `tmp/docs-artifacts/task_30de43f9/scene-archive-rechecked.log`，SHA-256 为 `766578A15C3CFD27FC164E92F4502B61A408A7F657A96EF07EE3842396A4DC3A`。 |
| `git merge -X ignore-cr-at-eol rewrite/v2` 和提交门禁 | 合入基线 `00df1a5`，生成 `30b11e0` | 合入命令退出 `1`，定位到 `controls.rs` 的点击焦点冲突。解决后提交退出 `0`，架构检查覆盖 26 个包，资产错误 0。日志为 `tmp/docs-artifacts/task_30de43f9/merge-adaptive-verifiers-commit.log`。 |
| `git merge-tree --write-tree -Xignore-cr-at-eol HEAD rewrite/v2` | 候选 `30b11e0` 与基线 `00df1a5` 的合入预检 | 退出 `0`，冲突 0。 |
| `git merge -X ignore-cr-at-eol rewrite/v2` 和提交门禁 | 合入 3D 导航链接基线 `201f62f`，生成 `8a57f29` | 合入命令退出 `1`，解决 56 处场景格式冲突后提交退出 `0`。架构检查覆盖 26 个包，资产错误 0。日志为 `tmp/docs-artifacts/task_30de43f9/merge-navigation-commit.log`。 |
| `git show <提交>:crates/me-scene/src/format.rs` 与冻结布局字段顺序核对 | 两种 `MSCENE73`、两种 `MSCENE74`、两种 `MSCENE75` | 退出 `0`。6 种布局的实体字段顺序与写入源一致，分别为 92、92、93、92、93、93 项。6 个场景字段及 33 个粒子字段顺序均一致。日志为 `tmp/docs-artifacts/task_30de43f9/archive-layout-field-order.log`。 |
| `git merge-tree --write-tree --name-only -Xignore-cr-at-eol HEAD rewrite/v2` | 候选 `8a57f29` 与基线 `91a47d2` 的合入预检 | 退出 `0`，冲突 0。 |
| `git merge -X ignore-cr-at-eol 4dbf631` 和提交门禁 | 合入 2D 相机多边形约束基线，生成 `dce7373` | 合入命令退出 `1`，解决 3 处冲突后提交退出 `0`。架构检查覆盖 26 个包，资产错误 0。日志为 `tmp/docs-artifacts/task_30de43f9/merge-camera-commit.log`。 |
| `git show <提交>:crates/me-render/src/camera_follow_data.rs` 与冻结字段顺序核对 | 两种 `MSCENE76`，写入源为 `8a57f29` 和 `4dbf631` | 退出 `0`，两种布局分别与原写入源的 94、93 个实体字段和 11、13 个相机字段一致。日志为 `tmp/docs-artifacts/task_30de43f9/archive-v76-field-order.log`。 |
| `cargo check --locked -p me-editor --message-format=short --config profile.dev.package.me-physics.debug=1 --config profile.dev.package.me-nav.debug=1 --config profile.dev.package.me-script.debug=1` | `dce7373` 的 Editor 类型检查。命令在合入前入队，合入后开始编译 | 退出 `101`。共享依赖缓存中 `rkyv`、`naga` 等元数据路径缺失，编译在 `me-base` 和 `wgpu-hal` 停止。日志为 `tmp/docs-artifacts/task_30de43f9/editor-check-scene76.log`。 |
| `git merge-tree --write-tree --name-only -Xignore-cr-at-eol HEAD rewrite/v2` | 候选 `dce7373` 与帧调试器合入后的基线 `dfa4efd` | 退出 `0`，冲突 0。预检生成树 `8764e51f5dbf221fe41164273d33faa7e2772d99`。 |
| `git merge --no-commit -X ignore-cr-at-eol rewrite/v2` 和提交门禁 | 合入 SpriteShape2D 控点编辑基线 `de7d000`，生成 `143fae4` | 合入退出 `1`，解决 3 处冲突。共享 Scene 辅助线入口保留液面、碰撞体和形状控点，提交输入保留两组件的焦点与 Prefab 字段。10 个合入相关 Editor 源文件的 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` 解析均退出 `0`。提交和推送均退出 `0`，资产错误 0。日志为 `tmp/docs-artifacts/task_30de43f9/merge-sprite-shape-commit.log`。 |
| `git merge-tree --write-tree --name-only -Xignore-cr-at-eol HEAD rewrite/v2` | 候选 `143fae4` 与基线 `de7d000` 的合入预检 | 退出 `0`，冲突 0。 |
| `cargo test --locked -q -p me-scene --lib --message-format=short --config profile.test.package.me-physics.debug=1 --config profile.test.package.me-anim.debug=1 --config profile.test.package.me-script.debug=1 --config profile.test.package.me-render.debug=1 -- buoyancy_effector_archive_tests camera_follow_v75` | 候选 `143fae4` 的归档复验，沿用共享 `target/` | 退出 `0`，11 项通过、0 项失败、498 项过滤。覆盖 `MSCENE77` 同实体写入和回读，`MSCENE73` 至 `MSCENE76` 各两种布局读入，旧相机矩形迁移，以及 `MSCENE72`、RON、事务和 Prefab。日志为 `tmp/docs-artifacts/task_30de43f9/scene-archive-scene77.log`，SHA-256 为 `15FEDD6AF5B40A026113706E02050620E6C36C95D3EEA81C26CDC1BC056A9F56`。 |
| `git merge --no-commit -X ignore-cr-at-eol rewrite/v2` 和提交门禁 | 合入 2D 粒子速度限制基线 `024f77b`，生成 `569ff6a` | 合入退出 `1`，解决 3 处归档冲突。两份 `MSCENE77` 的归档布局都可独立识别，合并后的写入版本升为 `MSCENE78`。6 个归档源文件的 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` 解析通过，提交和推送退出 `0`。日志为 `tmp/docs-artifacts/task_30de43f9/merge-particle-limit-commit.log`。 |
| `git show <提交>:crates/me-scene/src/format.rs` 与冻结布局字段顺序核对 | `143fae4`、`024f77b` 的两种 `MSCENE77` 与 `496dcf4` 的粒子 `MSCENE74` | 退出 `0`。依次核对 94、93、92 个实体字段，各有 6 个场景字段。旧、新粒子分别核对 33、34 个字段。日志为 `tmp/docs-artifacts/task_30de43f9/archive-v77-field-order.log`。 |
| 下方 Editor 缓存刷新命令 | `569ff6a`。队列 `85524-59537-1ab91931-08ff-41c4-b796-50d605869937` 在粒子合入后编译 | 退出 `101`。缓存刷新后通过依赖与 `me-scene` 编译。Editor 合入时保留了两个 `run_physics_verifier` 定义（`E0428`）。`254a5e5` 合并为一个分派并保留浮力验证。日志为 `tmp/docs-artifacts/task_30de43f9/editor-check-scene77-cache-refresh.log`，SHA-256 为 `0A5D669149DEFEE78401C2BE4E054A89BCB8C4DA0278EC51A8C7ED02DC74FCEF`。 |
| `cargo test --locked -q -p me-scene --lib --message-format=short --config profile.test.package.me-physics.debug=1 --config profile.test.package.me-anim.debug=1 --config profile.test.package.me-script.debug=1 --config profile.test.package.me-render.debug=1 --config profile.test.package.me-vfx.debug=1 -- buoyancy_effector_archive_tests camera_follow_v75 plv_` | 候选 `254a5e5` 的浮力归档、相机迁移及粒子速度限制 | 退出 `0`，17 项通过、0 项失败、498 项过滤。覆盖 `MSCENE78` 同实体往返，`MSCENE73` 至 `MSCENE77` 的 12 种布局、`MSCENE72` 旧档、字段缺省、编辑事务、Prefab 与粒子固定步对照。日志为 `tmp/docs-artifacts/task_30de43f9/scene-archive-scene78.log`，SHA-256 为 `68AEE78252B2A3A85A27645AC7FEF7645034E037C1C6E420EA5DB60A25277A36`。 |
| `git merge-tree --write-tree --name-only -Xignore-cr-at-eol HEAD rewrite/v2` | 候选 `254a5e5` 与基线 `8b91ebc` | 退出 `0`，冲突 0。 |
| 下方 Editor 缓存刷新命令 | 候选 `254a5e5` 修复验证分派后复跑，沿用共享 `target/` | 退出 `0`，耗时 2 分 05 秒，Editor 有 4 条编译警告。日志为 `tmp/docs-artifacts/task_30de43f9/editor-check-scene78.log`，SHA-256 为 `0809961DADEA850F6B89B3C2821496A0A868D7202AB19315252093CB1231D595`。 |
| `git merge-tree --write-tree --name-only -Xignore-cr-at-eol HEAD rewrite/v2` | 候选 `254a5e5` 与作者操作走查合入后的基线 `a2589f6` | 退出 `0`，冲突 0。 |

```powershell
$refreshPackages = 'me-physics','me-nav','me-script','me-render','rkyv','range-alloc','ordered-float','windows','windows-core','bytemuck','naga','naga-types','hashbrown','wgpu-naga-bridge','gpu-allocator'
$refresh = foreach ($package in $refreshPackages) { '--config'; "profile.dev.package.$package.debug=1" }
cargo check --locked -p me-editor --message-format=short @refresh
```

真实 `MSCENE72` 夹具由 `d71eb17` 的生产 Cook 生成。`crates/me-scene/src/format/fixtures/buoyancy_effector_v72.mscene.bin` 的 SHA-256 为 `78192C532B875CF2158AE413C81B73940D7E88448CEAB5AE3720B0BAE709B0E5`。

## 待批次验证

由 `task_e6fb9c51` 使用同一批冻结的 Windows Editor、Player 和 CLI。将源码提交、候选二进制 SHA-256、实际命令、退出码和用例结果登记到批次台账。报告、抓帧和临时 Cook 包写入 `tmp/docs-artifacts/task_30de43f9/`。

```powershell
$out = 'tmp/docs-artifacts/task_30de43f9'
$fixture = 'assets/physics-2d-buoyancy'
cargo test --locked -q -p me-cli --test buoyancy_effector_cook
& "$candidate/me-editor.exe" --nographics --verify-buoyancy-effector-2d "$out/editor.json" --buoyancy-effector-project $fixture
crew-build -- "$candidate/me-cli.exe" build $fixture --target windows --out "$out/cooked"
& "$out/cooked/me-player.exe" --nographics --verify-buoyancy-effector-2d "$out/player.json" --buoyancy-effector-project "$out/cooked"
& "$candidate/me-editor.exe" --capture-editor "$out/editor.png" --mscene "$fixture/assets/scenes/Main.mscene.ron" --select Liquid
& "$out/cooked/me-player.exe" --project "$out/cooked" --headless-capture "$out/player.png" --frames 0
```

- `BE2-01`～`BE2-06` 已核对解析真值、离水休眠、排除与恢复、多形状、多液面、固定子步以及 Rapier 碰撞和触发事件。同一验证输入可复用本次结果。
- `BE2-07` 已在归档单测核对旧档、字段缺省、关闭和 Prefab 覆盖。同一归档输入可复用结果。待测的 Cook 集成用例覆盖七种场景，双端回放核对夹具 `Liquid` 稳定 ID `41` 与 `Circular Float` 稳定 ID `42` 的首步。对照值为 `v=(2.5,-5/3)`、`ω=10/7`。
- `BE2-U01`～`BE2-U06` 核对字段边界、双向 Tab、反馈、提交和撤销重做、图元投影与可见性、Play／Pause／Step 与 Stop、保存重开和 Prefab 还原。150% 实际渲染缩放和独立 Player 的图元隔离由批次离屏取证。当前选择模型只有 `Option<Entity>`，空选进入自动回放，多实体选择场景没有对应的编辑器操作。
