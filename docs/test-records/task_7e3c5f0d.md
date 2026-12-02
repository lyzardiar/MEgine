# task_7e3c5f0d 静态网格 LODGroup 集成验证

## 变更范围

- 验证基线 `83f494c2bfc239114da0ee7c23264d923f29bab5` 包含选级 `5d6153b11a3721c012d4db35becd717cad36abd3`、归档 `dd20b9ff731e74aaed922679f7439c9a514d617a` 与 Draw 取证 `e909c4dce3324e36d2bfe1cc89a7216bcb02fa9c`。
- `crates/me-render/src/{lod_group,extract,passes}.rs` 和 `pbr_pipeline/urp.rs` 提取按稳定场景身份归属的成员。宿主按当帧实际目标和投影独立选级，同一计划向颜色和阴影提供选中成员，并公开世界参考球、覆盖率、请求级、生效级和诊断。
- `crates/me-scene/src/format/{lod_group,binary,spawn,prefab_edit}.rs`、`format/legacy/v41.rs` 及复制、Prefab、删除恢复入口保存稳定成员引用。合流版本写 `MSCENE42` 并保留 `MSCENE41` 解码，旧 RON 可缺省 `lod_group`。
- `crates/me-render/src/{frame_2d,frame_debugger}.rs`、`pbr_pipeline/frame_debug_3d.rs` 和 `passes/geometry.rs` 记录实际索引及实例范围、稳定身份、视口及相机，并冻结选级计划。各实际 Pass 的三角数按编码范围计算。

## 定向验证

- `cargo test -q -p me-render --lib lod -- --test-threads=1` 退出 `0`，12 通过，0 失败。包括 6 个 LD-01～06 真索引离屏用例及 6 个 CPU 选级和归属用例。LD-04 窄目标的 Forward／主光为 `0/48` 三角，LD-06 冻结目标保留 `144` 个 Forward 索引，末步与实时帧最大通道差 `0`。日志 `tmp/docs-artifacts/task_7e3c5f0d/me-render-lod.log`，SHA-256 `32eaf0474478788724b1f531795d83f2d11041036234b789b1cbd83455fb3a42`。
- `cargo test -q -p me-scene --lib lod_archive_` 退出 `0`，4 通过，0 失败，覆盖 RON／二进制往返、Play 快照、引用缺失与 Undo、复制及 Prefab。日志 `tmp/docs-artifacts/task_7e3c5f0d/me-scene-lod.log`，SHA-256 `60b52dfe1e2e3e3effd6808b3496c7c27a681183787d51b237f67701352ea5b5`。
- `cargo test -q -p me-scene --test lod_legacy41` 退出 `0`，1 通过，0 失败。临时从夹具提交 `518f8deeb7d18f4e01cc4e9a22ce384a5c43f591` 取用同名测试及 `Legacy41.mscene.{ron,bin}`，运行后清理这三个输入。旧二进制 SHA-256 `403d65c0641466009228d5ba506b6d33d89dd3f61b8254159bd760657164aa69`。用例确认冻结 RON 与二进制解码结果相同，两个未分组网格保持启用。日志 `tmp/docs-artifacts/task_7e3c5f0d/lod-legacy41.log`，SHA-256 `3a6555f3bd95156d18a7aa995f800af1ba8a7d5c8e3d75bb13a779ea06f55bc4`。
- 合入提交的 `merge-base --is-ancestor` 核对及限定渲染、归档路径的 `git diff --check` 均退出 `0`。

## 待候选验证

- QA 按 `docs/designs/static-mesh-lod-group.md` §4～5 在 `candidate-validation` 上统一构建原生 Release Editor／Player，执行 LD-01～06 的两端回放及 LD-07 的作者、旧档对照。覆盖实际 Scene／Game 同帧、普通帧与调试帧、主光／局部光计数、冻结末步逐像素、旧 3D 和 Frame Debugger 回归。
- 规格复现命令为 `crew-build -- python scripts/verify-static-mesh-lod.py --editor <Editor.exe> --player <Player.exe> --output tmp/docs-artifacts/static-mesh-lod`。命令随作者、夹具及候选验收任务集成后执行。当前合流版本的离屏渲染与归档检查证据见上节。
