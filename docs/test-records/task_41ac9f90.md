# task_41ac9f90 · 2D 虚拟相机正式回放修复

## 改动范围

- `scripts/verify-virtual-camera-2d.py` 补齐 Camera3D RON 必填字段和按钮焦点色，用实体缩放设置无纹理 Sprite 的世界尺寸。Overlay 的 WorldSpace 根进入实际归属相机的掩码。汇总器检查缺失投影、PNG 格式和尺寸、槽位代次以及 Undo 当帧优先级，旧档读回的连续位姿沿用 `1e-5` 容差。`--local-replay` 记录本地二进制指纹，冻结候选入口仍核验 Release 清单与源码身份。
- `crates/me-ui-bridge/src/virtual_camera_2d_replay.rs` 和双端回放入口从真实 ECS 分配器取得已删除索引并输出新旧代次。零尺寸保留上一有效尺寸的 Base 观测，屏幕呈现和输入捕获仍暂停。
- `crates/me-editor/src/headless_frame_debugger/virtual_camera_2d/author.rs` 读取虚拟相机前已受支持的 v52 RON，验证 Base 后备和缺省组件。作者 Game PNG 使用倍率 1，Inspector 保留独立离屏画幅。
- `crates/me-scene/src/format/spawn.rs` 与 `crates/me-scene/src/removed_entity.rs` 恢复被删候选的作者组件和被删 Base 的 Rig。`crates/me-scene/src/virtual_camera_2d.rs` 覆盖删除和 Undo 恢复配置与引用。

## 已执行

共享证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_41ac9f90/`。

| 验证 | 退出码及实测 | 回执 |
| --- | --- | --- |
| 正式夹具预检 | 0，21 个用例、134 帧，重复生成字节一致 | `preflight/run-123e3fbcd68f/receipt.json`，SHA-256 `9b359865d5c629eef41abc8760520e2b76f4f2634c4e369704383540d4e63d49` |
| e66a753 原冻结二进制的夹具差分 | 0，7 个用例双端 14/14。VC-04 合成、归属、Q 判色、重排掩码及 WorldSpace 捕获通过，VC-03 Resize 和空投影对账通过。整图最大通道差 0 | `frozen-fixture/run-0c421651a1b4/receipt.json`，SHA-256 `7424e50321ea6f0e9d4e32cb8d85f85fdc66ef414065b71aaeee6de12ac357bd` |
| 当前源码 Debug Editor 定向核验 | 构建、3 个宿主回放及逐帧断言重跑均退出 0，共 22 帧。VC-01 槽位 39 从代次 0 变为 1，赢家 `20 → 10 → 20`。VC-04 `0×0` 保留 Base 1，空抓帧，取消一次。VC-05 Undo、RON、二进制均为 `[10,11]`，v52 旧档恢复 Base `(-8,0,2)`，作者 Game PNG 为 `320×180` RGBA | `debug-editor-smoke/{VC-01-slot-reuse,VC-04-control-resize-cancel,VC-05-editor}/frames.json`，VC-05 帧回执 SHA-256 `4f0e7a5071835092fc757863f40130e1e09b5f1fdecf768238dc9fdfbfb06c38` |
| 新 Editor 与原冻结 Player 的作者存档兼容 | 0，Editor 16 帧与 Player 1 帧均通过。Player 读回同一份作者存档并选出 B，存档 SHA-256 `abd095a64c1bc2637d9c80748ca3f0a4011b50cc5d385e8a7598bc4ad30c4e68` | `author-compatibility/run-10cf7ae62da6/receipt.json`，SHA-256 `695fe63dffd0fb4cba11c1ed62a72c496f2d32e710b8b33d1832d7457e82227f` |
| 当前源码 Debug 双端定向回放 | 两个单包构建和回放驱动均退出 0。13 个用例、24 次宿主启动、129 帧通过。Editor 槽位 39、Player 槽位 27 均实际复用且代次 `0 → 1`。VC-04 合成抓帧双端最大 RGBA 通道差 0，归属及零尺寸取消通过。VC-05 的 Undo、RON、二进制、v52 默认回退及同一存档的 Player 读回通过 | `debug-replay/run-84a03b04d713/receipt.json`，SHA-256 `30896820671be6932b88dfcd8a7195e2e503fe640ba1543664664275ddf6732f` |

VC-05 初次断言退出 1，旧档位姿被按整数类型比较。改用浮点向量容差后，对原宿主输出重跑断言退出 0。Debug 双端回放使用 `a0e44a7` 的 Rust 源码与 `0a6eabb` 的驱动。回执记录双端二进制指纹、执行参数和各帧产物指纹。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/task_41ac9f90'
$frozen = 'G:/work/github/MEgine/tmp/shared-release-candidates/f7377eb'
python -B scripts/verify-virtual-camera-2d.py --preflight --output "$proof/preflight"
python -B scripts/verify-virtual-camera-2d.py --local-replay --editor "$frozen/me-editor.exe" --player "$frozen/me-player.exe" --output "$proof/frozen-fixture" --case VC-04-stack --case VC-04-world-owners --case VC-04-canvas-driven --case VC-04-control-order-mask --case VC-03-resize --case VC-01-base-and-pixel-perfect --case VC-04-world-capture
cargo build --locked -p me-editor --bin me-editor --message-format=short
cargo build --locked -p me-player --bin me-player --message-format=short
python -B scripts/verify-virtual-camera-2d.py --local-replay --editor "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --player "$frozen/me-player.exe" --output "$proof/author-compatibility" --case VC-05-editor --case VC-05-player
$debug = "$env:CARGO_TARGET_DIR/debug"
$cases = @('VC-01-slot-reuse', 'VC-01-base-and-pixel-perfect', 'VC-03-resize', 'VC-04-stack', 'VC-04-world-owners', 'VC-04-canvas-driven', 'VC-04-canvas-driven-large', 'VC-04-canvas-control', 'VC-04-control-order-mask', 'VC-04-world-capture', 'VC-04-control-resize-cancel', 'VC-05-editor', 'VC-05-player')
$caseArgs = foreach ($case in $cases) { '--case'; $case }
python -B scripts/verify-virtual-camera-2d.py --local-replay --editor "$debug/me-editor.exe" --player "$debug/me-player.exe" --output "$proof/debug-replay" @caseArgs
```

## 批次复验

原 QA 单 `task_2876aeec` 使用包含本任务的新共享冻结候选，执行正式驱动的 VC-01～VC-05 全矩阵，核验同源清单、逐帧 RGBA、输入归属、作者存档指纹和 Player 读回。覆盖相机栈 CS-01／03／05／06。视觉走查消费同一候选的 Inspector 离屏图和输入记录。

```powershell
python -B scripts/verify-virtual-camera-2d.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --candidate "$candidate/candidate.json" --output "$proof/frozen-retest"
```
