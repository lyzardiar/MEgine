# task_9afe3363 · 2D 粒子 T5 Scene 预算告警裁切

依据 [P2DC-10](../designs/particles-2d-collision-ue.md#52-逐项可复现走查清单p2dc-01--p2dc-10)，定向回执交 `task_2d76ce45`。

## 实现与范围

`crates/me-editor/src/particle_preview_ui.rs` 在 Scene 的标准停靠条超出可用高度时采用紧凑纵向排版。停靠预留与节点布局共用行高、留白及间距，保持 23 px 的播控行。原文本折行函数移至 `crates/me-editor/src/particle_preview_ui/wrap.rs`，以满足模块行数门禁。验证覆盖 T5 F2 完整告警、F3 即时恢复及累计 `Skipped 0/2`，同时复用原三档探针检查 Inspector、弹层、键盘导航和 Scene 输入隔离。

## 上游复用证据

读取主工作区 `tmp/docs-artifacts/task_c503a459/matrix-debug-r3/summary.json`，SHA-256 为 `5ac2f053af064c8e758206adf1d31cd89512b5c67c5e6833f9031419f607f76c`。原探针 26/27 组通过、退出 `1`。880×640 下 F2 停靠条底部为 `y=485`，Scene 裁切边界为 `y=451`，差 34 逻辑 px。复核原 F2／F3 PNG 解码后 RGBA 的 BLAKE3 与报告一致。F2 的琥珀文字第二行在裁切边界处中断，F3 保留了累计跳过数。

## 定向验证

| 离屏尺寸 | 断言 | 200 px Scene 的 F2 停靠条 |
| --- | --- | --- |
| 1600×900 | 9/9 | `y=368–639`，高 271 逻辑 px |
| 1024×720 | 9/9 | `y=238–509`，高 271 逻辑 px |
| 880×640 | 9/9 | `y=239–451`，高 212 逻辑 px，画布高 26 逻辑 px |

修复提交 `31f427084aafc9d9ab2ca414c8d225e691981768` 在同一矩阵上 27/27 组通过，退出 `0`，报告与拆分前的通过轮次逐字节一致。880×640 的 F2 在 `y=406–415`、`421–430`、`438–443` 显示三行琥珀字，逐行像素覆盖与其余两档一致。三档 F2 均为 `Queries 4/4 · Hits 2/2 · Skipped 2/2 · Clamped 0/0`。F3 三档均无琥珀告警，保留 `Queries 4/4 · Skipped 0/2 · Clamped 0/0`。复算 48 张 PNG 的原始 RGBA BLAKE3，均与报告一致。

实跑 GPU 为 AMD Radeon RX 6800 XT、Vulkan。离屏实际 DPI 缩放为 `1.0`（100%，1 逻辑 px 对应 1 捕获像素）。架构检查、`git diff --check` 和暂存区文档范围检查通过。首轮编译因 `me-scene` 找不到 `me-physics` 的 `AreaDirectionalForce2D` 与 `body_area_force_contributions` 退出 `101`。首次通过轮次及最终复跑均在受管队列中刷新当前工作树 `crates/me-physics/src/lib.rs` 的时间戳，使 Cargo 重验缓存，两次均退出 `0`。三轮日志及退出码均已归档。

## 复现与证据

从候选或集成工作树执行，输出到新的空目录。

```powershell
cargo run --locked --offline -q -p me-editor --bin me-editor --message-format=short -- --nographics --verify-particles-2d-narrow tmp/docs-artifacts/task_9afe3363/matrix-repro
```

主工作区证据目录 `tmp/docs-artifacts/task_9afe3363/`。`matrix-final/summary.json` 的 SHA-256 为 `1b6570bd7ed977d59a6e00c99a7fbef0846be80e3f25982be2ac8cb4ec6a3b3c`。`matrix-final/` 的 48 张全尺寸 RGBA 原帧中包含三档共六张 T5 F2／F3。`receipt-final-verification.txt` 记录解码、指纹和像素复核结果。

| 880×640 原帧 | RGBA BLAKE3 |
| --- | --- |
| `200px-880x640-t5-warning-f2.png` | `0962a1e237fe4c2df175a533d9fc669c63377a78e31edfe62df8285ef5d49e98` |
| `200px-880x640-t5-recovered-f3.png` | `9c341a05cfc90d0ee19e42f8beb3c38c59ff5e6d66ca8aa09a38f4c0387f9755` |

待批次验证为 `task_2d76ce45` 在集成候选上复跑同一矩阵。离屏缩放覆盖 100%，实际窗口的系统 DPI 按批次范围记录。
