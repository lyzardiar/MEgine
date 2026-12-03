# subtask_b5592874 静态网格 LODGroup 稳定成员与视口选级

## 变更与交接

- `crates/me-render/src/lod_group.rs` 定义作者组件、严格后代归属、稳定引用诊断、世界参考球和逐视口选级计划。组根渲染器、蒙皮和无有效归属的渲染器继续走普通提取。Scene 可以按目标组临时覆盖请求级或强制剔除。
- `crates/me-render/src/extract.rs` 保留视图可复用的 Draw 候选和所声明成员的诊断。`crates/me-render/src/lib.rs` 导出组、计划及诊断类型。
- `crates/me-render/src/pbr_pipeline/urp.rs` 以当前驻留网格表为每个视口重新选级。`build_lod_view_plan` 提供该目标实际相机和选级结果，`render_urp_with_lod_plan` 校验目标尺寸和资源代际后复用冻结计划。调用方须同时保留该帧的 `ExtractedScene` 以供光源、材质和蒙皮数据读取。`LodViewDiagnostics::record` 供宿主按逻辑视图记录原因出现与恢复。
- `crates/me-render/src/passes.rs` 为 `DrawPacket` 提供 `color_visible` 和 `lod_source`。URP 将可见过滤后的同级包交给 Forward，保留同一批未经过颜色视锥过滤的已选包供阴影 Pass 按既有规则判断。稳定网格身份来自内置名称、资产来源及名称，或匿名网格的位置和索引指纹。

## 本次检查与待测

- 新增 `lod_group.rs` 的 6 个定向用例，覆盖 LD-01～05 的 CPU 计划行为，含等值取细级、剪切和镜像、近面钳制、边界相交、Resize、零面积、资源级回退与恢复、视图预览隔离及 ECS 归属。批次执行命令为 `cargo test -q -p me-render --lib lod_group::tests`。
- `cargo check -p me-render --message-format=short` 和 `cargo check -p me-render --tests --message-format=short` 均通过，退出码 `0`，复用主工作区共享 `target/`。
- `git diff --cached --check` 通过，退出码 `0`。暂存区 `docs/` 变更为本测试记录。
- 集成批次复核 Editor Scene／Game 和 Player 的真实 Forward 与主光／局部光索引计数、场景资源重绑、冻结末步输出、作者操作和旧档等值。复现规格见 `docs/designs/static-mesh-lod-group.md` 的 LD-01～07。当前任务未生成抓帧或导出包。
