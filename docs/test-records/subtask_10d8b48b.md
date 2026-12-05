# subtask_10d8b48b · 虚拟列表闭式几何与稳定键对账

## 实现范围

- `crates/me-ui/src/virtual_list_math.rs` 实现固定行高闭式几何、严格正交叠可见窗口、overscan、同帧滚动重钳制与容量上界。
- `crates/me-ui/src/virtual_list_identity.rs` 实现精确 UTF-8 键校验与对账计划。计划保留同窗旧槽，先降序释放失配旧槽，再按目标索引升序绑定，最后裁剪冷槽。
- `crates/me-ui/src/lib.rs` 公开模块和公共类型。
- `crates/me-ui/tests/virtual_list.rs` 覆盖边界、非有限输入、同帧钳制、稳定键、释放顺序与万行池容量。

## 快速检查

| 命令 | 结果 |
| --- | --- |
| `cargo test -q -p me-ui --test virtual_list` | 已进入受管构建队列，等待结果。 |
| `python scripts/check-arch.py` | 退出码 0，检查 26 个 crate。45 条既有文件行数软上限警告，两个新模块符合 220 行预算。 |

## 待批次验证

- 接入归档和运行态后，验证释放、换绑、裁剪与实体生命周期的执行顺序，以及同窗重排中的 generation 和焦点保持。
- 使用共享的 Editor／Player 离屏候选验证 0、3、10,000 行切换、按压取消与双分辨率逐帧回放。当前定向测试使用纯数据槽位，跨包接入与双端运行属于批次验证。
- 本单只产生终端检查输出，无本地抓帧或运行产物。
