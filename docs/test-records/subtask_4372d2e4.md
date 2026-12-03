# subtask_4372d2e4 · RectMask2D Softness 双端验收驱动与失败回执

- `scripts/verify-canvas-rect-mask-softness.py` 执行 Editor 无头批量采证和 Player 离屏逐帧回放。双端各核对 36 帧的 MS-01～06 判定，输出候选、二进制、夹具及逐帧证据的 SHA-256，并保留命令、退出码、失败复跑参数和日志。
- `docs/designs/canvas-rect-mask-softness-verification.md` 约定夹具、宿主、历史及作者回执格式。历史 PNG 解码后全图逐通道比较，最大差必须为 0。渐变探针 RGB 容差为 1 LSB，Alpha 精确比较。模板还核对整张 stencil/CPU 二值通行图在柔化前后的一致性。
- `scripts/test-verify-canvas-rect-mask-softness.py` 用模拟宿主和真实 PNG 解码走完整驱动。覆盖正例及漏帧、重复探针、渐变越差、模板孔误判、额外取消、滚轮计数、投影错误、裁剪链缺层、历史 Alpha 偏差、旧档作者值与非零宿主退出码。

## 本轮快检

- `python scripts/test-verify-canvas-rect-mask-softness.py -v` 退出 0，13 项通过。日志位于 `tmp/docs-artifacts/canvas-rect-mask-softness/driver-selftest.log`，SHA-256 为 `7f30e8a3245c469c9068d5fd9585c59bc9c56a6ac09eda04db5f5f08cda2e5fb`。
- `python scripts/verify-canvas-rect-mask-softness.py --help` 退出 0。核对 `task_b65fc31b` 作者原始报告 SHA-256 `1f33f60e5a81201a2d28b3916750a623afb54e7a5667191aaf9b502219ae1f9c`，其 `frame_checks: false`。

## 待批次验证

`task_eb98f1f1` 使用同提交 Release Editor／Player、共享夹具及有来源的实现前双端原始捕获运行下列命令。当前集成分支缺少 MS-01～06 双端采证入口，正式 manifest、历史回执及原生帧尚未在本单验证。宿主及夹具按证据契约接入后，正式矩阵核对报告退出码、MS-01 最大通道差及 MS-02～06 逐帧数据。请同时执行同一候选 Editor 的完整作者回放和规格 §5 的既有 Canvas 回归。

```powershell
crew-build -- python scripts/verify-canvas-rect-mask-softness.py --editor <Editor.exe> --player <Player.exe> --candidate <集成提交> --output tmp/docs-artifacts/canvas-rect-mask-softness
```
