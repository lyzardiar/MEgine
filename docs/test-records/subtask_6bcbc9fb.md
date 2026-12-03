# P3D-06｜Editor Game 逐帧离屏事件

- 变更路径 `crates/me-editor/src/headless_frame_debugger/camera_stack_probe.rs`、`crates/me-editor/src/headless_frame_debugger/camera_stack_probe/frame_events.rs`。
- 入口用 Editor Play 和手动固定步运行既有场景。F0 是 Play 初始化完成且尚未推进固定步的帧。每次调用按步号升序从同一会话采集，重复步号只输出一次。Game 使用 320×180、1/60 秒、100% 渲染比例，无 GPU 时间戳，每步输出 `F<步号>/report.ron`。入口复用 Game 的相机、Canvas、相机栈和共享 `FrameCaptureReport`。仅生成报告，不保存场景，已有报告文件保留。
- 基线源码检查覆盖 `7355b4abb6f7e4d48caa8962a43c1716474f33a6` 与 `9f338fea88f18520c13092c9d43c9f2fcd86aa80`。两次提交的接线文件与本单基线的 blob 一致，固定步和 Game 冻结入口均存在。诊断可将本单提交单独纳入各自源码再构建。实测二进制来自本任务源码的 Debug `me-editor` 单包构建，未在两个历史源码上重新构建。两基线至本单的验收夹具无版本差异。

## 快速检查

在任务工作树根目录运行。复跑时使用新产物目录。以下四次离屏采集均退出 0。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/subtask_6bcbc9fb'
cargo run -q -p me-editor -- --nographics --capture-game-frame-events . assets/particles-2d/scenes/Main.mscene.ron 0,1,3 "$out/particles-main"
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --capture-game-frame-events . assets/particles-2d/scenes/Blend.mscene.ron 1 "$out/runtime/particles-blend"
& $editor --nographics --capture-game-frame-events . assets/particles-2d/scenes/Sort.mscene.ron 2 "$out/runtime/particles-sort"
& $editor --nographics --capture-game-frame-events . assets/physics-3d-events-layers/scenes/Main.mscene.ron 0,60 "$out/runtime/physics-main"
```

Debug Editor SHA-256 `ce59ea8e31e3f3024eb831a2b9857e75a05a4741c00ff01ff32321c9524db1b9`。七份报告均为 schema 2、GameView、320×180、Rgba8UnormSrgb，适配器 AMD Radeon RX 6800 XT，Vulkan 后端，AMD 驱动 26.11.2。各报告的 event_id 从 0 连续递增，绘制段、事件阶段和管线标签中均无 3D 粒子标记。2D Main 依次记录 0、3、4 个 solid quad，Blend 的有序批次分别为 3、1 个，Sort 记录 4 个。物理两帧均记录阴影、PBR 不透明及后处理事件。原始报告、各命令日志及 `report-verification.txt` 位于上述 `$out`。

| 原始报告相对 `$out` 的路径 | 绘制段 / 事件 | SHA-256 |
| --- | ---: | --- |
| `particles-main/F0/report.ron` | 1 / 1 | `fe81ac73d05472969ddd008d7cc132abb3c46b03d47b8f6103ffb8547543bdcc` |
| `particles-main/F1/report.ron` | 2 / 2 | `7ca8bb0b2381007ea51683cccbf8dadc720017a53f50c4ad16d9791f3176ac9a` |
| `particles-main/F3/report.ron` | 2 / 2 | `8be0d31cc9e1eafaa116dfaa5cab85f67dddd8cd4df1539ae0212367c278cf4a` |
| `runtime/particles-blend/F1/report.ron` | 2 / 3 | `1ec91390f9b286f27528a526d1f1f036b9533e89cd11943f6d1e1aba8cac62ff` |
| `runtime/particles-sort/F2/report.ron` | 2 / 2 | `a06c210bb6ee0dabdb4ccccae748c05f65b68fbcd907f2cfb8e53414714d24f6` |
| `runtime/physics-main/F0/report.ron` | 16 / 88 | `0186e7de417e7306fdb45a3296e17b49431ac1656fa1f1ecd27d3fcc8d2fa3cc` |
| `runtime/physics-main/F60/report.ron` | 16 / 88 | `9df597e32d1bff5087f264194a456b0ffc15e284ce135ca5438f8b972deab7d4` |

使用同一二进制执行 `& $editor --capture-game-frame-events . assets/particles-2d/scenes/Main.mscene.ron 0 "$out/missing-nographics"`，退出 1，提示必须加 `--nographics`，无报告产物。日志为 `missing-nographics.log`。

## 待批次验证

在冻结基线与集成候选上复跑同适配器、同场景、同步号，核对 Editor／Player 绘制事件与 2D 排序及提交数，结合离屏 RGBA8 像素见证完成 P3D-06。报告的编码耗时字段含实测时间，跨构建对账应比较结构化事件，不以报告文件哈希相等为条件。此单的 SHA-256 用于追溯原始报告。
