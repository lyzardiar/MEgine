# task_2d0da770 · 空间音频确定性采样与视觉夹具

## 夹具与稳定 ID

夹具工程位于 `assets/spatial-audio-mvp/`，入口 `meproject.ron` 指向 `scenes/SpatialArena.mscene.ron`。场景采用第 3 轮契约的 schema 58 和具名监听器；两台相机的底色分别偏冷和偏暖，便于离屏画面对照切镜。所有初始实体均为激活的根节点，单位旋转、单位缩放。

| Record ID | 层级序 | 实体 | 初始位置 | 初始组件状态 |
| --- | --- | --- | --- | --- |
| `10` | `0` | `Cam_West` | `(-10, 0, 0)` | 相机激活，监听器启用，Tier 0 胜出 |
| `20` | `1` | `Cam_East` | `(10, 0, 0)` | 相机待命，监听器启用，Tier 1 |
| `30` | `2` | `BoomMic_Center` | `(0, 0, 5)` | 独立监听器禁用 |
| `100` | `3` | `Emitter_Beacon` | `(-6, 0, 0)` | 空间音源，音量 `1.0`，循环，启动自动播放 |
| `101` | `4` | `Emitter_UiFlat` | `(100, 0, 0)` | 非空间对照，音量 `0.8`，单次播放，手动触发 |

两个音源均以 `pitch = 1.0`、距离 `2.0 / 22.0` 引用 `audio/sfx_beacon_tone.wav`。WAV 的 GUID 为 `2c108f0a-0b8c-53d9-8edf-6e8105a08a2d`，与场景引用一致。场景、WAV 与 5 个回放 JSON 均配有 schema 2 的 `.meta`。`scripts/check-frost-asset-meta.py` 将这 7 对纳入暂存门禁。`scripts/check-spatial-audio-tone.py` 从成品独立读取并验证 PCM 数据。

## 双端固定步复现

每个 `replays/SP-*.json` 都从未修改的 `SpatialArena` 启动新会话。夹具按 Player 已提交的 `version: 1` 计划契约编排，步骤从 `1` 起，`ops` 依序在本步调度前应用。Editor 批次探针按相同的 Record ID、操作顺序和步号执行。两端按 60 Hz 推进，每步 800 个采样帧，统计 `[512,768)` 双声道峰值及 RMS，对照功能规格 §4.3 的 `1.5e-3` 容差。

| 输入 | 步数 | 复现与对账重点 |
| --- | --- | --- |
| `replays/SP-01.json` | 6 | 将西侧听者移到原点，依次采样五向平移及重合死区。 |
| `replays/SP-02.json` | 4 | 西侧听者在原点，音源固定于 `(+6, 0, 0)`，依次偏航 `0° / +90° / +180° / -90°`。 |
| `replays/SP-03.json` | 7 | 近界、远界、静音保活与重入。`a..f` 核对同一语音及游标。`g` 停用 `#100` 后触发 `#101`，单独测得非空间居中输出。 |
| `replays/SP-04.json` | 3 | `a` 把 `#100` 移到原点，`b` 把 Game 相机切至 `#20`，`c` 禁用 `#20` 的监听器并启用 `#30`。此时 `#20` 相机仍激活，`#10` 监听器启用且相机待命，竞争顺序为 Tier 0 `#30`、Tier 1 `#10`。胜出 `#30`，无同层冲突。 |
| `replays/SP-05.json` | 3 | `a` 直接从初始场景禁用 `#10` 与 `#30` 的监听器，切至东侧相机，并把 `#100` 移至 `(+6, 0, 0)`。仅 `#20` 有效。`b` 移除 `#20` 的监听器，同帧回退原点并核对单次 `NoActiveListener`。`c` 在 `(+6, 0, 5)` 创建默认启用的独立监听器 `#40`，同帧接管。`a..c` 核对同一语音及游标。 |

在仓库根目录执行。`$player` 使用 `task_084039e8` 候选清单中的 Player 路径。若使用已打包工程，`$project` 改为清单对应的工程目录并使用其启动场景。

```powershell
$inputs = 'assets/spatial-audio-mvp'
$project = $inputs
$player = 'tmp/shared-release-candidates/<sha>/me-player.exe'
$out = 'tmp/docs-artifacts/spatial-audio'
New-Item -ItemType Directory -Force -Path $out | Out-Null
foreach ($id in 'SP-01', 'SP-02', 'SP-03', 'SP-04', 'SP-05') {
    $actions = "$inputs/replays/$id.json"
    $steps = (Get-Content -Raw $actions | ConvertFrom-Json).steps.Count
    & $player --project $project --nographics --frames $steps --audio-capture-actions $actions `
        --headless-audio-capture "$out/$id-player.wav" --audio-capture-report "$out/$id-player.json"
    if ($LASTEXITCODE -ne 0) { throw "$id failed with exit code $LASTEXITCODE" }
}
```

Editor 的作者态与生命周期走查沿用 UE §5.1。以 `#100` 走查距离联动 `25.00 / 25.01`、一次撤销恢复 `2.00 / 22.00`、外圈拖到 `30.0` 的取消与提交，以及 `880×640` 下 `200 px` Inspector。以 `#10/#20/#30` 对照胜出、待命、冲突与回退。检查 Scene Gizmo 和 Game 隔离时保留同一回放状态。`SP-06` 用原始场景分别做 RON/BIN 往返和历史夹具兼容；Editor 在 `#100` 试听后进入 Play，运行中移到 `(+12, 0, 0)`、改最小距离 `4.0`、切东相机并移除 `#10` 的监听器。`Pause` 游标增量为 `0`，`Step` 增量为 `800`，`Stop` 对账场景、选中、撤销栈与脏标。Editor 离屏入口和实际命令由候选回执登记。[功能规格 §4.1～4.4](../designs/spatial-audio-authoring.md#4-原创可测空间音频夹具采样真值表与验收规程) · [UE §5.1](../designs/spatial-audio-authoring-ue.md#51-七步可复现界面与采样对账走查规程) · [第 3 轮交接 §2](../designs/spatial-audio-authoring-round3.md#2-共用仲裁空间同步与夹具切换)

## 快速检查与批次范围

- `python scripts/check-spatial-audio-tone.py` 退出 `0`。RIFF PCM16 单声道，48 kHz、9600 帧、19244 B。上升过零间隔 `64` 帧，频率 `750 Hz`，峰值 `0.5`，RMS `0.3535522639041434`。抽样索引 `0, 8, 16, 32, 48, 63` 的 PCM 整数依次为 `0, 11585, 16384, 0, -16384, -1606`。波形由 `round(16384 * sin(2πn/64))` 的 64 帧周期重复 150 次原创合成。SHA-256 为 `30fc455f663582fff391ace0abea93cf4c2f665b2424a9fccc418c33d7c359bd`。本地采样回执 `tmp/docs-artifacts/spatial-audio/task_2d0da770/tone.json`。
- 定向 Python 静态核对退出 `0`。核对 5 个根实体的 ID、层级序、位置与组件，双音源引用的 GUID，5 个计划的 23 步以及按公式推演的 §4.3 峰值与 RMS。独立起始状态下复核 `SP-04c` 吊麦胜出、西侧待命，`SP-05a` 仅东侧有效，随后零候选回退及 `#40` 接管。本地回执 `tmp/docs-artifacts/spatial-audio/task_2d0da770/fixture-static.json`。
- `npm run check:asset-meta` 退出 `0`。检查 118 个资产，缺失、未暂存、错误均为 `0`，空间音频计入 1 个 Scene、1 个 Audio、5 个 Raw。`python scripts/check-arch.py` 与 `git diff --cached --check` 退出 `0`，架构门禁报告 45 条既有文件长度软阈值警告。
- 待 `task_084039e8` 用集成监听器迁移与作者工具的冻结 Release 核对真实加载、混音、语音连续性、SP-06 及离屏界面。任务分支的引擎基线仍为 schema 57，夹具使用第 3 轮增量契约的 schema 58，现有基线加载器无法验收具名监听器。
