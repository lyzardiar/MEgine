# 一维混合树逐步取证

任务 `subtask_b0932188`。依据 `docs/designs/animator-blend-tree-1d.md` §4–5（`9cafe494`）。

## 变更

- `crates/me-scene/src/animation_2d/{mod.rs,blend_tree_evidence.rs}` 定义夹具回放、固定步顺序检查、运行时快照和 JSON 记录。
- `crates/me-editor/src/{main.rs,headless_animator_blend_tree_1d.rs}` 接入 Editor Game 的 Play、F0 事件派发、固定步 Step、Stop。无图形入口支持整个矩阵或一个场景。
- `crates/me-player/src/{args.rs,headless_capture.rs,headless_capture/animator_blend_tree_1d.rs}` 在原生 Player 离屏会话内取证。使用原有场景加载、脚本会话、素材预检与 Canvas 固定步进。

## 两端命令

在带齐夹具的集成工程根目录运行 PowerShell。以下命令使用 QA 共享候选，按实际候选短 SHA 替换 `<shortSha>`。环境已有非候选的 Debug 二进制时，可把 `$editor`、`$player` 指向本轮实际路径。每端使用独立输出目录。

```powershell
$editor = Resolve-Path 'tmp/shared-release-candidates/<shortSha>/me-editor.exe'
$player = Resolve-Path 'tmp/shared-release-candidates/<shortSha>/me-player.exe'
$out = 'tmp/docs-artifacts/subtask_b0932188'
& $editor --nographics --project . --verify-animator-blend-tree-1d "$out/editor"
if ($LASTEXITCODE -ne 0) { throw "Editor trace failed ($LASTEXITCODE)" }
$scenes = @(
    'assets/animator-blend-tree-1d/scenes/BlendTree.mscene.ron',
    'assets/animator-blend-tree-1d/scenes/MissingTracks.mscene.ron',
    'assets/animator-blend-tree-1d/scenes/Interrupt.mscene.ron',
    'assets/animator-blend-tree-1d/scenes/InvalidTree.mscene.ron',
    'assets/sprite-canvas-animation/scenes/Animator.mscene.ron'
)
foreach ($scene in $scenes) {
    & $player --nographics --project . --scene $scene --animator-blend-tree-1d-trace "$out/player"
    if ($LASTEXITCODE -ne 0) { throw "Player trace failed for $scene ($LASTEXITCODE)" }
}
```

Editor 可追加 `--scene <工程相对场景路径>` 单选场景。Player 每次通过 `--scene` 选一个场景。BlendTree 场景为三套独立 Play 会话，参数预置在 F0 派发前应用。所有输出以 JSON 保存。

| 场景 | 输出文件 | 步范围 |
| --- | --- | --- |
| BlendTree | `weights.json`、`fractional.json`、`exit.json` | F0–F9、F0、F0–F12 |
| MissingTracks | `missing-tracks.json` | F0–F4 |
| Interrupt | `interrupt.json` | F0–F10 |
| InvalidTree | `invalid-tree.json` | F0–F2，记录回退片段起点与首个区间事件 |
| Animator | `legacy.json` | F0–F30 |

文件顶层含 `schema_version`、`case`、`steps`、`event_summary`。每行含 BT1-06 字段，另有目标片段 `clip_guid`、`local_tick` 和树诊断。输入 `"NaN"` 是文本哨兵。`trees` 保留各角色的状态时钟和参数，顶层参数优先取目标活树，否则取源活树。没有活树时，`parameter_effective` 为 null。`children` 包含零权重子项，按角色和阈值索引记录。`transition.active` 含边索引、进度和冻结源标记，`started` 与 `completed` 分别记录当步开始和完成的边索引。硬切的 `active` 为 null，起止边索引相同，权重为 1。`channels` 读取采样后实际 Sprite／Canvas 组件，帧值用 `{guid,slice}` 表示。`events` 使用脚本槽提交后的运行时送达回执，按实际顺序输出；各参数用原事件枚举的 JSON 表示，例如无参数为 `"None"`。

## 校验与待测

- 局部检查在当前任务工作树临时带入父分支 `c1afd1f` 的运行时与夹具输入，共享主工作区增量缓存。临时依赖不纳入本单提交。
- `cargo check -p me-player --message-format=short` 退出码 0。
- 首轮 `cargo check -p me-editor --message-format=short` 退出码 101。共享缓存复用了旧 `me-anim`，报 `BlendTree1D` 和新版时钟接口缺失。重试通过 `crew-build` 串行保护源文件时间戳刷新、包检查与定向用例，复用同一个共享缓存。
- 重试 `cargo check -q -p me-editor --message-format=short` 退出码 0。
- `cargo test -q -p me-editor --bin me-editor headless_blend_tree_trace_records_f0_nan_and_legacy_cut -- --nocapture` 退出码 0，1 通过、0 失败。实测 F0 送达 A0 并保留零权重子，F6 顺序为 C6、C0，F9 输入为 `"NaN"` 且有效值为 0。合计 7 条事件成功提交，跳过、回滚均为 0。旧场景 F29 为 Idle／tick 29／slice 7，F30 为 Alert／tick 0／slice 19，两步均无活跃过渡，F30 同步开始并完成边 0。
- 本地原始证据在 `tmp/docs-artifacts/subtask_b0932188/editor-spot-check/`。`weights.json` SHA-256 为 `def7e0bc2c27009243a703a01e04bdc5dde5b80704f9351dc15b521d1f92c175`，`legacy.json` SHA-256 为 `5cfd54c242d59b81aab7ee464050f371f8b4883b3f8cc81af5999d492a46af0f`。

`task_1b7a2e1f` 消费两端 JSON，逐项核对规格真值和两端一致性。`task_71a172ce` 负责共享 Release 候选、Player 离屏实跑、双端正式回归以及 Cook/VFS 回归。
