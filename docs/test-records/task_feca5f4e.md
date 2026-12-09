# task_feca5f4e · Canvas 脚本命中栈

## 变更与范围

- `docs/designs/canvas-script-raycast-all.md` 定义脚本签名、正式 Game 快照生命周期、与原始指针拾取共用的顺序及 CRA-01 至 CRA-10 的独立预期。
- 本单为规格，不计入功能测试批次。运行时与 SDK 入口由实现任务交付。

## 本次检查

| 检查 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| 源码对照 | 用 `rg -n 'hit_test_detail_filtered|publish_script_coordinates|roots.sort_by' crates/me-ui-bridge/src` 定位后阅读实现。检查 `crates/me-ecs/src/hierarchy.rs` 的同级键、`crates/me-ui/src/rect_layout.rs` 的坐标映射及规格列出的 SDK 和宿主入口。 | 定位命令退出码 0。确认当前首项取自节点逆序遍历，禁用且允许命中的控件可成为首项，正常布局有既有快照发布点。 |
| 文档与夹具 | 用 `python -B -` 执行文档断言。核查 CRA 编号、预期栈与首项列，解析 3 个规格／测试路径。用夹具常量单独验算 CRA-03、06、07、08 的矩形、裁剪与采样分区。 | 10 组表内静态检查通过，退出码 0。 |
| 暂存完整性 | `git diff --cached --check`、`git diff --cached --name-status -- docs`。 | 退出码均为 0。暂存区仅含本任务的两个 Markdown 文件。 |

## 待验证与风险

- CRA-01 至 CRA-10 的运行验收待实现后执行。重点核对禁用控件首项、视口换版、临时布局隔离及实体索引重用。
- 本次无编译、运行、抓帧或临时证据文件。独立预期值与检查结论记录在规格和本页。
