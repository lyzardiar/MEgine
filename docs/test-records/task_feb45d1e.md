# task_feb45d1e · Mixer 低通 48 kHz PCM 真值

依据 [低通规格 §2、§4](../designs/audio-mixer-group-low-pass-round3.md)、[混响 §4 RV-02](../designs/audio-mixer-group-reverb.md) 和 [策划复算](task_018641ed.md)，交付 `scripts/verify-audio-mixer-low-pass.py`。脚本仅用 Python 3.10+ 标准库，生成 28 个子用例的原创 48 kHz 双声道交错 IEEE Float32 输入、双声道独立校准标记、源相对事件表和参考输出。每个子用例使用独立会话，A、B 分开供源，稳定组 ID 和路由要求见生成的清单。

静态参考对读回的 Float32 样值做双精度卷积。动态参考对每帧展开乘积和，独立处理打断、旁路清零和重新参与。混响采用四条延迟线的闭式抽头。校验器核对 WAV 样本数、逐位干声与正零、逐帧绝对误差、整周期 RMS 增益、独立校准、绝对命令帧、命令参数及生命周期回执。LP-01 兼容混响沿用 RV-02 的 `1e-6` 逐样本误差，其他用例使用低通规格的 `3e-6`、频响使用 `0.02 dB`。

## 复跑

```powershell
$oracle = 'scripts/verify-audio-mixer-low-pass.py'
$root = 'tmp/docs-artifacts/task_feb45d1e'
python $oracle generate
python $oracle self-test
python $oracle plan --case LP-04-snapshot-cutoff --out "$root/actions.json"
python $oracle plan --case LP-04-snapshot-cutoff --calibration --out "$root/calibration-actions.json"
python $oracle verify --case LP-04-snapshot-cutoff --host editor --capture "$root/synthetic/LP-04-snapshot-cutoff"
```

候选验收时，按 `fixtures/manifest.json` 配置每个子用例的路由、插入和快照，将对应目录的 `A.wav`、`B.wav` 分别送入 A、B。另开干声会话，从 A 直通播放 `fixtures/calibration.wav`。在采集前确定源起点，两轮使用同一起点。计划与校验器均接受 `--origin`。默认起点为 0，LP-06 单步默认为 550，使源帧 1050 落在绝对帧 1600。采集前安排相应的延迟起播或源前导静音。校准和实际采集各自按 `ceil((起点 + 源区间帧数) / 800)` 提供固定步数，校准源区间为 5 帧。校验器验证前导静音、校准标记及其尾随静音，按该起点索引主输出。

每个实测用例的采集目录放 `calibration.wav`、`calibration.json`、`master.wav`、`report.json`，用对应的 `--host editor` 或 `--host player` 执行 `verify`。两份 JSON 沿用 v2 回执，要求报告实际 WAV 的帧数、样本数、首个非零帧及实际动作帧。快照同帧子例必须回报两条命令。LP-06 单步回执需包含 `playing`、`paused`、`mock_frames`、`steps`。场景切换回执需报告 `scene` 和 `snapshot`，初始标记快照名为 `neutral-marker`，重置回 `Default`。Editor Stop→Play 使用真实 Stop 和 Play，Player 重启用 `LP-06-player-before` 与 `LP-06-player-after` 核对切换前脉冲及新进程首 4800 帧，启动证据由候选批次记录。

## 实测与指纹

- `generate` 和 `self-test` 均退出 `0`。28 个合成正例通过，8 个注入故障均被拒绝。三处频响为 `−0.17056 / −3.01030 / −19.42681 dB`。LP-03 的 361 个稳定旁路帧双声道逐位一致。
- 分别通过 `verify` 运行 `synthetic/missing-frame`、`synthetic/wrong-frame`、`synthetic/over-tolerance`，进程退出码均为 `1`。另覆盖缺动作、错快照参数、负零、偏移的干声校准和单步长度错误。
- `npm run check:asset-meta` 和 `python scripts/check-arch.py` 均退出 `0`。两次独立生成的清单 SHA-256 一致。原始证据在 `tmp/docs-artifacts/task_feb45d1e/`，含 `fixtures/`、`synthetic/`、`self-test.log` 与 `step-plan.json`。

| 指纹 | SHA-256 |
| --- | --- |
| `fixtures/manifest.json` 文件 | `62319616ff3bf456d8cb4a66d24d62ba71677a681184fea71ce9c671302096fc` |
| 逐用例 A/B PCM 摘要集合 | `7c46081a4954c41a331967da3ac882d0182e51b4a4d0a92e3441189f149d5cc8` |
| 逐用例参考 PCM 摘要集合 | `059bff17ffed525fc1ad7a8f345a3a419ac9f95c04340480d3ffaf5dd2856c80` |
| `fixtures/events.json` 文件 | `9c7f5c71e00f2524018bfd2826bc453128b3e7a58bf3a1a5c1127fdc134a663a` |

本单完成参考生成与校验器自测。生产双端 PCM、LP-01 旧路由和 Mixer 文件字节不变、Cook 及作者事务留给共享 Release 批次。基线 Editor 单步入口拒绝单步窗口内的其他动作，候选需支持该窗口内按绝对帧应用低通命令。基线 Player 的 v2 动作入口也尚缺低通与场景切换接线。事件表保留规格帧供候选接入。
