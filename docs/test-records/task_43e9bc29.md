# task_43e9bc29 · 2D 物理旋转盒形扫掠

## 实现与范围

- `crates/me-physics/src/box_cast2d.rs` 暴露只读 `PhysicsWorld2D::box_cast`，基于同步后的宽相位找候选。盒对盒用连续分离轴求交，其余形状由 Parry 做形状扫掠。先取全局最小距离，再从差值不超过 `1e-6` 的命中中按 `(HierarchyOrder, Entity::to_bits())` 决胜。起始重叠返回零世界距离、起点中心和反向单位方向。
- `crates/me-script/src/{host_api.js,physics_2d.rs,sdk_behavior.d.ts}` 和 `crates/me-scene/src/script_host.rs` 接入原生 QuickJS。`ctx` 与 `ME` 均提供 `boxCast2D(origin, size, angleDegrees, direction, maxDistance, options?)`。`size` 是全宽、全高，角度为世界空间逆时针度数，扫掠保持朝向且归一化方向。命中返回只读 `{entity, distance, center, normal, isSensor}`，其中 `center` 是命中时扫掠盒的中心。非法数值和无命中返回 `null`。
- `options` 支持 `layerMask`（无符号 32 位，默认全层）、`includeSensors`（默认 `false`）、`includeSolids`（默认 `true`）、`excludeSelf` 和 `excludeEntity`，后两者同时生效时须指向同一实体。
- `assets/physics-2d-box-cast/assets/scenes/Main.mscene.ron` 与 `assets/physics-2d-box-cast/assets/scripts/BoxCastChecks.js` 是固定夹具，场景和脚本均有 `.meta`。共享回执位于 `crates/me-scene/src/box_cast_2d_probe.rs`。Editor Play 与 Player 启动同步后在 `onAwake` 执行同一脚本，任何失败、缺失或重复用例均使入口非零退出。
- `crates/me-physics/src/box_cast2d/tests.rs` 以逐次生效的碰撞体锁定 BC-03 倒序注册和实体编号次键。场景夹具覆盖层级顺序和容差链。

## 快速检查

| 命令 | 实测结果 |
| --- | --- |
| `cargo test --locked -q -p me-physics --lib box_cast2d` | 退出 0，5 通过、0 失败。首轮额外的圆形法线检查发现 `4.38e-5` 的切向偏差，已按圆心到盒面最近点修正，复跑通过。 |
| `cargo test --locked -q -p me-scene --lib box_cast_script_entry_runs_at_f0_in_both_session_modes` | 退出 0，1 通过、0 失败。同一 QuickJS 夹具在 Editor 和 Player 会话各通过 BC-01～05，两个第 0 帧回执逐字段一致。首试因共享增量缓存复用旧版 `me-physics`／`me-script` 退出 101，刷新当前工作树的变更源码时间戳后复跑通过。 |
| `cargo check --locked -p me-editor -p me-player --message-format=short` | 退出 0。旧代码有 4 条未使用项告警。 |
| `node --check assets/physics-2d-box-cast/assets/scripts/BoxCastChecks.js` 与 `node --check crates/me-script/src/host_api.js` | 均退出 0。 |
| `python -B scripts/check-arch.py` | 退出 0，25 个 crate，40 条既有文件行数告警。 |
| `npm run check:asset-meta` | 退出 0，Frostbound 89 个资产、0 个错误。另核对盒扫掠夹具 2 对 sidecar 的 Importer 和 GUID，确认场景引用与脚本 `.meta` 一致。 |
| `git diff --cached --check` | 退出 0。 |

原始日志位于 `tmp/docs-artifacts/task_43e9bc29/`。`physics.log` 的 SHA-256 为 `cd8a9b750186dd9e1042b9ce1ceff47dafd25ee90c832c433d2bbdbab05668bf`，`script-entry-retry.log` 为 `4dc1a2cc890feb4b87c8220b5985bf4b44c0cdfea414c9bf79a2f14887ced566`。首次编译日志为 `script-entry.log`。

## 待批次验证

`task_2736f17b` 冻结同一集成提交的 Editor／Player 候选，使用各自的正式入口运行。对比 `box-cast-2d.json`，确认 `frame = 0`、`fixed_step = 0`、BC-01～05 全部通过、`errors` 为空，并核对两端的命中数据。入口接受可选的 `--box-cast-project <目录>` 以使用夹具副本。日志和回执保存在 `tmp/docs-artifacts/`。

```powershell
$proof = 'tmp/docs-artifacts/task_43e9bc29'
& $editor --nographics --verify-physics-2d-box-cast "$proof/editor"
& $player --nographics --verify-physics-2d-box-cast "$proof/player"
Get-FileHash -Algorithm SHA256 "$proof/editor/box-cast-2d.json", "$proof/player/box-cast-2d.json"
```
