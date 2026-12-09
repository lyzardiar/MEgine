# subtask_969bd7ea｜Editor 与 Player 粒子显式发射无头回放

## 变更

- `assets/particles-2d-script-emit/` 提供共用项目、PSE-02 传感器场景、PSE-05 重启场景、脚本和对应的 `.meta`。
- `crates/me-editor/src/headless_particles_2d_script_emit.rs` 使用 Editor Play 与 Stop。内含的 `headless_particles_2d_script_emit/shared.rs` 在生产固定步调度中采样。
- `crates/me-player/src/particle_script_emit_replay.rs` 使用 Native Player 的场景加载、会话启动和停止。两个宿主用同一夹具和回放逻辑。
- `crates/me-vfx/src/runtime.rs` 与 `crates/me-vfx/src/simulation.rs` 提供一次性种子源注入。PSE-05 随机轮在 F0 初始化前注入，重启仍调用生产逻辑。
- `scripts/verify-particles-2d-script-emit.py` 按 PSE 编号将两端实测与规格 §5.1 独立真值分别比较，并比较两端结果。

## 验证范围

PSE-02 使用两个零步帧、一个双子步帧和一个单子步帧。碰撞触发器在 F1 产生真实的 `onTriggerEnter2D` 回调。检查零步帧和帧末回调的排队结果、每步出生与粒子年龄。

PSE-05 用 `onAwake` 验证启动请求，用运行时 Restart 重置发射器，再走全局 Stop 和 Play 重进。分别检查固定种子和随机种子，验证重启前与 Stop 前的请求都被清除。两端记录全局步、本地步、Play 与发射器代际、请求返回值、出生来源、ordinal、实际 seed、年龄、中心及累计计数。进程内代际按等价关系比较。

## 本次快速检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python scripts/verify-particles-2d-script-emit.py --self-test` | 20 个 PCG 整数匹配。等价代际通过，7 种错误回执被识别。 | 0 |
| `node --input-type=module --check` | 通过标准输入检查两个夹具脚本。 | 均为 0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <回放模块>` | 三个回放 Rust 文件解析通过。 | 均为 0 |
| `npm run check:asset-meta` | 154 个资产检查完成，缺失、未跟踪和错误均为 0。 | 0 |
| `git diff --cached --check` | 暂存差异检查通过。 | 0 |
| `python scripts/verify-particles-2d-script-emit.py --editor tmp/docs-artifacts/missing-editor.exe --player tmp/docs-artifacts/missing-player.exe` | 缺失候选时，两端退出码均为 127，门禁正确失败。 | 1 |

负向回执位于 `tmp/docs-artifacts/particles-2d-script-emit-qpfuop4p/verdict.json`，SHA-256 为 `06e9b47a15abbb094b832d93f3a42eb5ecb022356a90d47dd204cc677b5b055c`。

`cargo check -p me-vfx --message-format=short` 在共享构建队列等待期间取消。编译未开始，无编译结果。

## 待集成验证

宿主单接入 `headless_particles_2d_script_emit::run_if_requested(&args)` 与 `particle_script_emit_replay::run_if_requested(&args)`，在窗口启动与通用参数处理前消费 `--nographics --verify-particles-2d-script-emit <输出目录>`，按各宿主现有回执入口传播错误。Native Player 的 Stop 需要经生产路径清理 CPU 2D 粒子运行时和请求队列，回放会检查该状态。

候选构建完成后，从仓库根目录运行以下命令。

```powershell
python scripts/verify-particles-2d-script-emit.py --editor <候选-me-editor.exe> --player <候选-me-player.exe>
```

门禁退出码 0 表示两端均正常退出，PSE-02 与 PSE-05 的固定、随机轮均匹配。退出码 1 表示执行、回执或真值比对有失败。命令、两端原始 `replay.json`、宿主日志及 `verdict.json` 写入 `tmp/docs-artifacts/particles-2d-script-emit-*/`。

候选构建和双端运行由集成验证执行。真实物理回调、启动前排队及 Stop 后重进的实跑结果待记录。
