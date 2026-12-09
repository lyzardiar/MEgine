# subtask_a37cfb59 · RI-06 离屏指针隔离

## 变更与验证范围

- `crates/me-editor/src/headless_render_texture/runtime.rs` 在现有 RT 无头入口注册 `RI-06-Pointer-Isolation`。探针使用 16 MiB 验证线程运行 Windows Debug 夹具。
- `crates/me-editor/src/headless_render_texture/runtime_pointer.rs` 复用 `IsolationAndResize`，在 Play 内为 `HudMagenta` 启用按钮，并为 `AuxCam` 添加可射线命中的 Camera Canvas 按钮。用 `MiniMap256` 的实测像素验证离屏按钮覆盖两组输入位置。`(60,60)` 与 `HudMagenta` 重叠，`(110,60)` 位于主按钮范围外。两点各通过 Game View 生产路由发送 Move、左键 Press、左键 Release。
- 依据 `docs/designs/canvas-raw-image-round3.md` §2、RI-06 和 `docs/designs/camera-render-texture.md` §2.2、§4.2。报告逐条记录主画面命中、接收者、捕获变化和点击，以及离屏命中、接收、捕获和点击。任一断言失败时退出非零。

## 无头复现

```powershell
cargo run -q -p me-editor -- --nographics --verify-camera-render-texture-runtime . RI-06-Pointer-Isolation 1280 720 tmp/docs-artifacts/subtask_a37cfb59/1280x720
cargo run -q -p me-editor -- --nographics --verify-camera-render-texture-runtime . RI-06-Pointer-Isolation 1024 768 tmp/docs-artifacts/subtask_a37cfb59/1024x768
```

## 实测记录

- `python scripts/check-arch.py` 退出 0。49 项既有软限制告警，无错误。
- 定位记录：加入验证线程前，Windows Debug 中 RI-06 和既有 `S1-A` 在默认主线程栈上均退出 `-1073741571`（`0xC00000FD`）。后续通过 RI-06 的专用线程复测。
- 1280×720 用上述 `cargo run` 实测退出 0。1024×768 复用同一共享 `target/debug/me-editor.exe` 执行相同参数，退出 0。GPU 为 AMD Radeon RX 6800 XT，后端 Vulkan。
- 两档均得到 `LiveProduced`、256×256、槽位 5，两点均采到离屏按钮蓝色 `[0,0,255,255]`。6 条事件均路由至 Game View。`HudMagenta` 在 `(60,60)` 命中 3 次，按下捕获，松开释放并点击 1 次。`(110,60)` 无命中。离屏命中、接收、捕获及点击均为 0。
- 故障对照：将 `assets/camera-render-texture` 复制到 `tmp/docs-artifacts/subtask_a37cfb59/negative-project/assets/`，仅将副本内 `HudCyan` 的 `raycast_target` 改为 `true`。将第一条复现命令的项目参数 `.` 改为该 `negative-project`，输出目录改为 `tmp/docs-artifacts/subtask_a37cfb59/negative`。实测复用共享 Debug 二进制，退出 1，报告记录 `(110,60)` 的三条意外命中，两个离屏覆盖判据仍通过。
- 报告位于 `tmp/docs-artifacts/subtask_a37cfb59/{1280x720,1024x768,negative}/pointer-isolation.json`，依次对应 SHA-256 `8b2077cbf17c038adf9c9fa2fbaa58f0821c085e7b3e8221d6590bb881b64e14`、`bba76373937960e1f4d7ede5ed07c57ccdc242b2650da011da0e7ebc41f8ffa3`、`66b684492e4cf80ca17813cdd3b3dc4840c741592e94545cd949e48da9425d6d`。
- `git diff --cached --check` 退出 0。暂存区的 `docs/` 变更仅包含本任务记录。

## 待批次验证

- 本探针覆盖 Editor Game View 的鼠标输入隔离。RI-06 的旧内容像素、归档及其余 RT 行为，以及 Player 验收，由对应批次验证。
