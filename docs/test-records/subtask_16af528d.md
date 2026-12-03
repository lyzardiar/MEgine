# subtask_16af528d · Canvas Scrollbar 运行时定向回归

## 交付范围

- `crates/me-ui-bridge/tests/canvas_scrollbar_runtime.rs` 新增 9 个独立集成用例。测试从 `assets/canvas-scrollbar/meproject.ron` 解析启动场景，使用 400×300、DPI 1 的 overlay 视口。每个用例独立恢复 ECS 场景。旧路由对照复用项目内的 `Legacy39.mscene.ron` 与 `Legacy39.mscene.bin`。
- 只通过公开 CanvasRuntime／CanvasFrame 和 AccessKit 宿主入口驱动与取证。手柄矩形取 `scrollbar_status` 的同帧局部几何并投影回目标坐标。进度误差限 `1e-5`，位置误差限 `0.01 px`，未选轴和事件计数精确比较。账本验证稳定 ID、轴、旧／新值与来源。
- SB-01 核对双轴 25% 手柄和 150 px 中点及作者数据。SB-02 核对滚轮、独占拖动、镜像单次计数、旧档位移及嵌套正交接管。SB-03 核对普通和 fitted Resize、零溢出、回到起点及单次取消。SB-04 核对两轴隔离、禁用轴、Unrestricted 和独立模式。SB-05 核对停用与删除、同名替代、Undo 恢复、旧 Release、诊断及语义拒绝。SB-06 核对 Tab、键盘、DPad、语义动作、焦点和关联目标。另按 UE 规格核对横纵轨道半开尾边与 Clip 链内外命中。
- 本单仅新增集成测试和此验证记录。运行态装饰样式、200 px Inspector 热区与双端离屏候选仍由下游验证。

## 本次快速检查

| 检查 | 命令／操作 | 实际结果 |
| --- | --- | --- |
| Rust 测试源语法与格式 | `rustfmt --check --edition 2024 --config max_width=160,use_small_heuristics=Max crates/me-ui-bridge/tests/canvas_scrollbar_runtime.rs` | 退出 0 |
| 夹具静态检查 | `python -` 读取项目清单、场景、文件头与 sidecar | 退出 0。确认启动路径、400×300、两条滚动条、旧 RON 无 `ui_scrollbar`、旧二进制头 `MSCENE39`，三份场景 sidecar 均存在 |
| 提交范围 | `git diff --cached --check`、`git diff --cached --name-status -- docs` | 退出 0。文档暂存范围仅此记录 |

夹具 SHA-256

- `Main.mscene.ron` `7cd4cfb489106880bade06e5fc542d824dcb2d21cd41e7703153d2d7b797952f`
- `Legacy39.mscene.ron` `7fa0aabe9d074be86a096e726967c520dff378df22c5b912de1f2b301befaf67`
- `Legacy39.mscene.bin` `03d7c7e60578b8e3d39f02e0d9605491f394c72e1417cd553aeaf725917ab7eb`

## 合流后运行

```powershell
cargo test -q -p me-ui-bridge --test canvas_scrollbar_runtime
```

本任务分支 `b197537` 尚未包含运行时公开入口，按父分支统一验证约定保留编译及运行待测。定向用例无窗口、无抓帧、无磁盘输出。若在合流后收集控制台原始输出，保存到 `tmp/docs-artifacts/canvas-scrollbar/`。
