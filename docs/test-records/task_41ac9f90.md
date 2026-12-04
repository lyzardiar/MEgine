# task_41ac9f90 · 2D 虚拟相机正式回放修复

## 改动范围

- `scripts/verify-virtual-camera-2d.py` 补齐 Camera3D RON 必填字段和按钮焦点色，用实体缩放设置无纹理 Sprite 的世界尺寸。Overlay 的 WorldSpace 根进入实际归属相机的掩码。汇总器检查缺失投影、PNG 格式和尺寸、槽位代次以及 Undo 当帧优先级。`--local-replay` 记录本地二进制指纹，冻结候选入口仍核验 Release 清单与源码身份。
- `crates/me-ui-bridge/src/virtual_camera_2d_replay.rs` 和双端回放入口从真实 ECS 分配器取得已删除索引并输出新旧代次。零尺寸保留上一有效尺寸的 Base 观测，屏幕呈现和输入捕获仍暂停。
- `crates/me-editor/src/headless_frame_debugger/virtual_camera_2d/author.rs` 读取虚拟相机前已受支持的 v52 RON，验证 Base 后备和缺省组件。作者 Game PNG 使用倍率 1，Inspector 保留独立离屏画幅。
- `crates/me-scene/src/format/spawn.rs` 与 `crates/me-scene/src/removed_entity.rs` 恢复被删候选的作者组件和被删 Base 的 Rig。`crates/me-scene/src/virtual_camera_2d.rs` 覆盖删除和 Undo 恢复配置与引用。

## 已执行

共享证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_41ac9f90/`。

| 验证 | 退出码及实测 | 回执 |
| --- | --- | --- |
| 正式夹具预检 | 0，21 个用例、134 帧，重复生成字节一致 | `preflight/run-123e3fbcd68f/receipt.json`，SHA-256 `9b359865d5c629eef41abc8760520e2b76f4f2634c4e369704383540d4e63d49` |
| e66a753 原冻结二进制的夹具差分 | 0，7 个用例双端 14/14。VC-04 合成、归属、Q 判色、重排掩码及 WorldSpace 捕获通过，VC-03 Resize 和空投影对账通过。整图最大通道差 0 | `frozen-fixture/run-0c421651a1b4/receipt.json`，SHA-256 `7424e50321ea6f0e9d4e32cb8d85f85fdc66ef414065b71aaeee6de12ac357bd` |

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/task_41ac9f90'
$frozen = 'G:/work/github/MEgine/tmp/shared-release-candidates/f7377eb'
python -B scripts/verify-virtual-camera-2d.py --preflight --output "$proof/preflight"
python -B scripts/verify-virtual-camera-2d.py --local-replay --editor "$frozen/me-editor.exe" --player "$frozen/me-player.exe" --output "$proof/frozen-fixture" --case VC-04-stack --case VC-04-world-owners --case VC-04-canvas-driven --case VC-04-control-order-mask --case VC-03-resize --case VC-01-base-and-pixel-perfect --case VC-04-world-capture
```

## 批次复验

原 QA 单 `task_2876aeec` 使用包含本任务的新共享冻结候选，执行正式驱动的 VC-01～VC-05 全矩阵，核验同源清单、逐帧 RGBA、输入归属、作者存档指纹和 Player 读回。覆盖相机栈 CS-01／03／05／06。视觉走查消费同一候选的 Inspector 离屏图和输入记录。

```powershell
python -B scripts/verify-virtual-camera-2d.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --candidate "$candidate/candidate.json" --output "$proof/frozen-retest"
```
