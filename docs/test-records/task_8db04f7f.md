# task_8db04f7f｜2D 开放边缘碰撞体规格与派单

- 变更为 `docs/designs/edge-collider-2d-round3.md` 及本记录。基线 `6daeacc9284a036453f3f9570a1373d11d860809`。核对了既有 Polygon 作者操作、物理查询和 BoxCast、Editor／Player 回放入口、当前 BIN 魔数。开放链首版采用双面零厚度几何，挂载支持独立静态、固定刚体和位置运动学刚体。
- 使用 PowerShell here-string 传入 `python -`，检查 §1～6、EC-01～09、相对链接、复用路径及 `git show 6daeacc:crates/me-scene/src/format/binary.rs` 的 `MSCENE61`。独立核算 EC-01～05、EC-08、EC-09 的落体及滑行参考值、转角支撑高度、开口与点距离、镜像坐标、传感器步号、旧形状 TOI 和 BoxCast 距离。退出码 `0`。
- 提交检查使用 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`。本次只有规格，没有编译或运行验证，没有本地产物。待后续通过规格 §6 的定向检查及共享候选执行 EC-01～09。接缝接触修正和历史 BIN 嵌套归档是实现后需要优先验证的风险项。原始报告、离屏帧和复现命令由验收留在 `tmp/docs-artifacts/edge-collider-2d/`。
