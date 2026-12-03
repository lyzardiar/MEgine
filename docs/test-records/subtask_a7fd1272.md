# 复合碰撞体 2D｜Editor 后台入口与现有抓帧

- `crates/me-editor/src/headless_composite_collider_2d.rs` 将既有 CO-07 回放与共享 `runtime::run` 接到同一条无头 CLI。固定步 Host 通过生产场景文档入口打开夹具，通过 Editor Play 从第 0 步开始，通过场景切换和析构走生产 Stop。
- 作者回放继续生成 `editor-author-receipt.json`、`project/assets/author.mscene.ron` 和 `project/assets/author-saved.mscene.bin`。`--composite-collider-capture` 继续启用既有离屏抓帧。共享回放另写 `editor-runtime-receipt.json`。两段都执行并各自保留回执，任一段失败使 CLI 返回非零。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet crates/me-editor/src/headless_composite_collider_2d.rs` 语法解析退出 0。`git diff --check` 退出 0。既有 CO-07 的 3 通过、0 失败可对账上游作者回执，SHA-256 为 `6107b6ff6cdfab8a1f86fb6b724fe5c90b83194e943e04e32494782b81a8734e`。 [上游作者验证](task_acd90f7f.md)
- 首轮联调的 `cargo run` 退出 101，临时快照缺少 CO-06 调用的 `PhysicsWorld2D::collider_handle_is_live`，三个 E0599 均出自 `runtime/remaining.rs`。原始记录为 `tmp/docs-artifacts/composite-collider-2d/subtask_a7fd1272/editor-run-01.log`，复跑快照补齐了并行子单提供的诊断接口。
- 第二轮源码已和 `26aa051`、`a22200c` 逐文件对账，`cargo run` 仍在同一接口退出 101。原始记录为同目录的 `editor-run-02.log`，联调源码指纹为 `replay-source-sha256.txt`。前两轮均未进入 CLI。
- 并行子单的 `cargo check -q -p me-editor --message-format=short` 退出 0。其 Editor 宿主 SHA-256 `8c83bacd57245d8a7c3d2435e0135721756ce7097ba092dcc4654c3e48d4feae` 与本单提交逐字节一致，物理接口和 CO-04～06 源文件也与本单复跑快照一致。 [共享探针验证](subtask_b6e0db7f.md)

## 同次 Debug 无头实测

- 第三轮通过受管 Cargo 重编 `me-physics` 和 `me-editor`。执行下方命令时用 `-v` 记录编译诊断，输出子目录为 `editor`。CLI 退出 **1**，两份回执都已写入。Editor 可执行文件 SHA-256 为 `d5d8627ab13fb7bc6b0106ff93b38eb677384de8dcc82451f2093a1b3aa2fd15`。
- `editor-runtime-receipt.json` 为 **5 通过、1 失败**，SHA-256 `06c9d6a8c1b78f9c03904f73d09a00ea16838d156428cea82cd8c81a4d625a49`。CO-02～06 均有 F0 和后续固定步。CO-01 在 F1 采到球 #200 → 组 #100 的一次 Enter，法线为 `[0,-1]`。共享探针固定断言组 #100 → 球 #200，在 F1 中断，F2～F210 未执行。共享探针需依据碰撞参与者排序规则将接触法线换算为朝向圆球，再核对接缝与 210 步滑动。 [2D 物理事件约定](../designs/physics-2d.md)
- `editor-author-receipt.json` 为 **3 通过、0 失败**，SHA-256 `07f673c2cfaaefd5ffd313428dc0d1aa948532bd0bb2885e8f9d92456ede1232`。CO-UE-03、旧档和 Tilemap 槽检查均通过。已校验 18 张 PNG 均为 880×640。`project/assets/author.mscene.ron` 和 `project/assets/author-saved.mscene.bin` 已产出，二进制头为 `MSCENE44`。
- 主工作区 `tmp/docs-artifacts/composite-collider-2d/subtask_a7fd1272/` 已保留 `editor/` 下的两份回执、离屏帧、夹具和归档，以及 `editor-run.log`、`editor-run.exit` 和分轮源码指纹。发布后的两份回执和两份归档 SHA-256 与原件一致。临时联调源码已撤回。

## 父分支合并冲突复检

- 执行 `git merge -X ignore-cr-at-eol agentcrew/task_90796b9d`。在 `crates/me-editor/src/headless_composite_collider_2d.rs` 保留固定步入口和独立作者回执，将夹具安装接到父分支的 `shared::install`。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet crates/me-editor/src/headless_composite_collider_2d.rs` 和 `git diff --cached --check` 退出 0。定向源码检查退出 0，确认入口仅改模块声明和安装调用，旧 RON、MSCENE41、Tilemap 资产和 sidecar 的名称与嵌入字节来源一致。初次源码比较把常量可见性计入差异，退出 1，改为比较名称和值后通过。
- `cargo check -p me-editor --message-format=short` 在编译前取消，未取得本轮编译结果。本轮采用定向静态复检，CO-01 的 F1 失败仍以合并前同次无头回执为据。

## 合流后复跑

```powershell
cargo run -q -p me-editor --bin me-editor -- --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/subtask_a7fd1272/editor-rerun --composite-collider-capture
```

共享 `runtime.rs` 与 CO-04～06 场景分别来自并行提交 `26aa051` 和 `a22200c`。合流后复验 CO-01 至 F210，并执行正式同提交 Release 双端报告对账与离屏走查。
