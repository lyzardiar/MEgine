# task_867cfc75 渲染纹理共享 Release 复验

## 候选与范围

- 集成主干 `origin/rewrite/v2`、本任务取版及远端查询均为 `b42b0311e952c29dd5919bc0635c706edf25e0a4`，包含按钮修复 `822de1d40d763c349f7f5ee3a957f19c839c8eb6`。8 份既有清单均有构建输入差异。最近的 `e33fbfaf` 与本候选有 3 个 Editor 源文件差异，锁文件一致。
- 从托管工作树运行 `cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short`，退出 `0`。复用 `G:/work/github/MEgine/target`。候选为 Windows x64 MSVC Release，默认功能。仅冻结本批要求的 Editor。
- 共享目录以下路径均以 `G:/work/github/MEgine/` 为根。`tmp/shared-release-candidates/b42b031/candidate.json` 的 SHA-256 为 `e25248d96dfca0428b473f0f2a3ce1121ca62a2ae325d4e921d22eb2fcdc1f87`。同目录 `me-editor.exe` 的 SHA-256 为 `8cbeac7ee84575d968a08f4219ea0c192aa102863c3edb08b7f30ce74161f860`。锁文件 SHA-256 为 `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`。
- 依据 `docs/designs/camera-render-texture-ue.md` §4.3 和 CRTU-02、11。沿用 `docs/test-records/task_d77c1f64.md` 的 b92cd5b 历史通过证据。该候选 12 对双端全画幅的 MAE_RGB 和最大通道差均为 0，Windows 闭包退出码为 0、3、3。本批范围为 Editor 定向补验。

## 冻结 Editor 实测

从任务工作树根运行。下表中 `$exe` 为冻结 Editor，`$out` 为 `G:/work/github/MEgine/tmp/docs-artifacts/task_867cfc75`。

| 命令 | 退出码与结果 |
| --- | --- |
| `& $exe --nographics --verify-camera-render-texture "$out/authoring" --authoring-only` | `0`。7 组通过。CRTU-02 包含创建、重名、5 类非法尺寸、Revert、Apply、设备钳制和显存读数。CRTU-11 的 880×640 整窗 Inspector 宽 200 px，24 控件、18 标签、预设 3＋2、启用按钮中心解析到父动作，零裁切重叠。报告 `authoring/authoring-report.json`。 |
| `& "$out/capture.ps1" -Editor $exe` | 6 次 `--nographics --capture-editor` 均退出 `0`。880×640 整窗 PNG 为 `asset.png`、`asset-lower.png`、`asset-linear.png`、`image.png`、`image-lower.png`、`image-missing.png`。 |
| `python -B "$out/verify-pixels.py"` | `0`。18 个按钮标签均有字形像素且边界在按钮内。逐帧指纹及按钮边界见 `pixel-report.json`。 |
| `& $exe --nographics --verify-camera-render-texture-runtime . S2-1 1280 720 "$out/rtDebugger"` | `0`。`AuxCameraPass:Mirror128` 先写入槽 #2，主 Canvas 后读。颜色和深度附件均为 128×128。步 0 回放生成 `attachment.png`；越界步 6 返回有效范围 0..=5，未生成非法附件。附 `rtDebugger/report.ron`、`replay-steps.json`、`game.png`。 |
| `& $exe --nographics --verify-frame-debugger "$out/frameDebugger"` | `0`。正式入口回放及工作区检查通过，保留 `frameDebugger/ui/880x640.png`、`880x640-state.png` 等侧栏整窗。 |

## 同源 Release 交互探针

运行 `& "$out/run-manual-apply.ps1"`，调用 `cargo test --release --locked --offline -q -p me-editor --bin me-editor --message-format=short -- qa_867cfc75_ --nocapture --test-threads=1`。退出 `0`，2 项通过、0 项失败。探针以同一候选源码和 Release 配置编译，在独立测试程序中使用真实 Editor 输入及渲染路径。冻结 Editor 的现有无头入口把作者 Apply 和运行渲染分开执行，因此手动 Apply 首帧和专用 RT 侧栏取证来自测试程序。仅临时注入 `#[cfg(test)]` 探针，测试结束后源码按原字节恢复。探针、运行脚本及标准输出保存在 `$out`。

- **CRTU-02 手动 Apply**。Edit 态生产者在 Apply 前后均为 `LiveProduced`。离屏 UI 命中 `RtApplyBtn::label` 的父按钮并发送按下和抬起。草稿期间磁盘保持 256×256，点击后写为 512×256。第一次后续渲染的槽位保持 #5，有效尺寸 512×256，200×100 内接框位于 y=70..169，两个外侧探针透出主屏蓝色，内容探针命中珊瑚色。Apply 前后 40,000 像素的监视区黑像素均为 0。见 `probe/apply-report.json`、`probe/before-apply.png`、`probe/first-frame-after-apply.png`。
- **CRTU-11 RT 专用侧栏**。真实侧栏捕获 Mirror128，点击辅助 Pass 行选中步 0。1600×900 整窗显示独立提交、三个辅助 Pass 和 128×128 颜色目标。见 `probe/rt-sidebar.png`、`probe/rt-sidebar.json`。冻结版同场景的附件及槽位证据见上表。
- 首次探针编译因从共享引用移出 `RenderTextureStatus` 报 E0507，退出 `1`。日志 `manual-apply-first-attempt.log` 保留。调整探针状态读取后重跑通过。

## 交接

- 仅提交 `docs/test-records/task_867cfc75.md`。正式规格、业务源码及测试夹具与取版内容一致。没有待执行的 Editor 定向用例。手动 Apply 的证据边界见上节。
- 候选清单、整窗原帧和报告供 `task_e0a87178` 复审。`tmp/docs-artifacts/task_867cfc75/evidence.json` 汇总 83 个证据文件的尺寸与 SHA-256，其 SHA-256 为 `99346f02adaa3a9053863ccb398c7c20ef1e4f7fa0b3f5720c783696f88f2e55`。证据收集命令为 `python -B "$out/collect-evidence.py"`，退出 `0`。复核冻结 Editor 为 x64，PE 栈预留 1 MiB。

## 保留的 Debug 失败

`task_a10e9cc5` 原 Debug 运行 `--nographics --verify-camera-render-texture-runtime . S2-1 1280 720 <输出目录>` 主线程栈溢出，退出 `-1073741571`（`0xC00000FD`）。原日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_a10e9cc5/frame-debugger.log` 的 SHA-256 为 `41f7a617c7af42e342f184f79470835a9edbb5001a5ca1c32559d253900361eb`。本轮保持冻结 Release Editor 原始 PE 字节。
