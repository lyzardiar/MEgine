# subtask_f342b888 · 2D 粒子拖尾作者配置与固定步采样

## 变更路径

- `crates/me-vfx/src/config.rs`、`crates/me-vfx/src/lib.rs` 增加可选作者数据、默认值、字段校验和公开类型。
- `crates/me-vfx/src/simulation.rs`、`crates/me-vfx/src/simulation/particle.rs`、`crates/me-vfx/src/simulation/trails.rs` 增加固定步采样、共享点池和只读提取。
- `crates/me-vfx/src/simulation/trails_tests.rs` 覆盖 PT2-01～06 的 CPU 模拟与作者数据。

## 定向验证

命令 `cargo test -q -p me-vfx simulation::trails_tests` 退出码 0。10 项通过，0 项失败，74 项由过滤器排除，测试执行用时 0.05 秒。使用主工作区的共享 `target/`，在任务隔离工作树执行。

用例覆盖固定步出生、移动、等距、静止、Local／World 位姿、自然与碰撞致死、冻结与相位回绕、同一步替换、显式与子发射出生、3 点与 65,536 点预算、读取期间无推进、同 seed 重播、预热、停用清理及旧 RON 默认值。3 点夹具 F1～F4 点数为 `2,3,3,2`，累计拒绝为 `0,1,2,2`。生产夹具接受第 65,536 点，拒绝第 65,537 次净增长，满额历史继续滚动。

`python scripts/check-arch.py` 退出码 0。26 个包通过架构检查，报告 56 条软限制警告，含已有的 `simulation.rs` 文件长度警告。

`git diff --cached --check` 退出码 0。`git diff --cached --name-status -- docs` 退出码 0，文档暂存区仅新增本任务记录。

## 下游接口

- `ParticleSimulation2D::trails(key)` 返回发射器代际、拖尾配置和模拟空间到世界空间的变换。`particles()` 按绘制顺序提供 ordinal、当前线性 RGBA 和从旧到新的点及完成步号。可用于与 Quad 按 ordinal 合并。
- `ParticleSimulation2D::trail_stats()` 返回可用的拖尾发射器标志、会话当前点数和累计预算拒绝数。`set_max_trail_points_per_session` 支持小预算夹具。`clear()` 重置会话统计。

## 待集成验证

- 场景 BIN 需要冻结 schema 72 并分配新 schema 与魔数。旧档转换补 `trails: None`，包括 `crates/me-scene/src/format/legacy/` 内的 V14、V17、V23、V44、V69 和 V71 粒子转换。集成检查命令为 `cargo check -p me-scene --message-format=short`。旧 BIN 兼容性由场景迁移夹具验证。
- Inspector 200 px、预览播控与详情、色带离屏像素、旧 BIN 只读和保存重开使用集成候选验证。
- 本次编译报告 `crates/me-physics/src/world2d/collider_distance2d.rs` 已有的 `fetch_update` 弃用警告。
- 本任务验证使用控制台回执，无本地抓帧或原始测试文件。
