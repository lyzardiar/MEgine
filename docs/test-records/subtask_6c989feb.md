# 区域定向力｜Editor Game 共用回放与 Stop 恢复

## 变更范围

- `crates/me-editor/src/main.rs` 分发 `--nographics --verify-physics-2d-area-force <输出目录>`，可用 `--area-force-project <夹具根目录>` 覆盖默认的 `assets/physics-2d-area-force`。
- `crates/me-editor/src/headless_area_force_2d.rs` 通过生产场景打开和 Game Play/Stop 接入 `ProbeHost`。共用驱动调度固定步，保存与 Player 同结构的 `trace.json` 并校验共同真值。
- `crates/me-editor/src/headless_area_force_2d/authoring.rs` 在临时副本验证删除、添加、角度及掩码事务。运行期间删除组件后推进固定步，Stop 后通过稳定 ID 检查配置、脏标记、两栈的记录 ID 与顺序，并执行恢复后的撤销重做。保存重开验证配置落盘。旧 RON 在打开前、打开后和无编辑 Play/Stop 后分别核对 SHA-256，并检查组件缺省和干净状态。

## 定向检查

```powershell
cargo run -q -p me-editor --message-format=short -- --nographics --verify-physics-2d-area-force tmp/docs-artifacts/subtask_6c989feb/editor
```

本地产物路径为 `tmp/docs-artifacts/subtask_6c989feb/editor/trace.json` 和 `tmp/docs-artifacts/subtask_6c989feb/editor/af04-authoring.json`。

首轮编译退出码 1，Stop 后查询组件时与事务日志借用冲突（E0502）。已调整断言取值顺序。第二轮退出码 1，共享缓存中的 `unicode-ident` 依赖文件写入失败（os error 3）。已按上方命令使用受管队列重试。新模块 Rust 语法解析及 `git diff --cached --check` 均退出 0。

## 待批次验证

- 冻结 Release 候选的双端逐步对账以及基线可执行程序旧场景对照交给 `task_bf15c973`。Inspector 窄栏、键盘链路和 Scene 箭头由并行作者链路和冻结候选视觉走查验证。
- v49 旧二进制解码与固定步对照沿用上游定向测试记录。临时项目采用仓库旧 RON 和区域力共用夹具，运行不依赖窗口或 GPU。 [上游归档与 Player 验证](task_b870ed93.md)
