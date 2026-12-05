# task_393be20a 场景叠加双端无头验收

- 继承 `f9c7b54` 与原任务后续提交 `f18c8bf` 的脚本，使用已合入的 `35c5675` 实体计数口径。变更路径为 `scripts/verify-additive-scene.py`、`scripts/verify_scene_startup.py`、`scripts/test-verify-additive-scene.py`、`crates/me-editor/src/play_scene_switch.rs`。
- A1～A5 分别检查实时实体总数、叠加的五个命名实体、代次和句柄、父子引用、脚本计数、生命周期顺序、纹理驻留与失败前后的状态。统一汇总双端所有探针，退出 0 需要全部验收通过。
- C1、C2 的标准启动均不传 `--scene`，检查 Ready、解析出的默认场景、清单 SHA-256 与 Player 首帧采样。Editor 验证器保存两份独立的 C2 夹具，分别验证缺省 `scenes` 时派生单项索引 0，以及把 Sanctum 移至首行后同步保存 `startup_scene`。C4～C6 读取 Single、纹理和 Editor Stop 原始回执。

## 存量回执与失败断言

```powershell
$root = 'G:/work/github/MEgine/tmp/docs-artifacts'
python scripts/verify-additive-scene.py --reconcile "$root/task_9f36c33e/debug-editor/verification.json" "$root/task_9f36c33e/debug-player/verification.json"
python scripts/test-verify-additive-scene.py
```

- 对账退出 0。Editor 27 步通过，Player 26 步通过、Editor Stop 1 步不适用。Editor 首次加载／卸载为 `8 → 13 → 8`，Player 为 `7 → 12 → 7`。
- 存量 Editor SHA-256 `995d05829ae1d2def7d0c511cbede2954ce48f7eb64bf32fa747d583f59e0d2a`，Player SHA-256 `b250cb3df1f807538e23920876c60e73a9a5f20955acefafaf07ba228bd13979`。
- 模拟测试退出 0，3 项通过。两个宿主的正例均被接受，缺报告、进程非零、事件乱序、记录 ID 冲突、已退役子句柄复用、主状态漂移和加载／卸载计数偏差逐项命中预期诊断。缺报告测试预置了陈旧回执并验证其被清除。

## Debug 双端候选

使用主工作区共享 Cargo 缓存，在本任务工作树分别执行 `cargo build -q -p me-editor` 和 `cargo build -q -p me-player`，两次均退出 0。本轮运行使用任务证据目录内的二进制硬链接，验收前后复算 SHA-256。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_393be20a'
python scripts/verify-additive-scene.py "$out/candidate" --output "$out/debug"
```

以下命令中的路径均以 `$out` 为根，二进制分别为 `candidate/me-editor.exe` 与 `candidate/me-player.exe`。

| 验收 | Editor 参数 | Player 参数 |
| --- | --- | --- |
| A1～A5 | `--nographics --verify-additive-scene debug/editor` | `--nographics --verify-additive-scene debug/player --project debug/editor/sandbox` |
| C4、C5 和 Editor C6 | `--nographics --verify-project-scene-list debug/editor-single` | `--nographics --verify-project-scene-list debug/player-single` |
| C5 GPU | `--nographics --verify-project-scene-list debug/editor-single --verify-single-render-residency` | `--nographics --verify-project-scene-list debug/player-single --verify-single-render-residency` |
| C1、C2 旧工程及重排 | `--project <project> --nographics --hub-result debug/editor-startup/<case>.ron` | `--project <project> --width 320 --height 180 --frames 0 --headless-capture debug/player-startup/<case>.png --hub-result debug/player-startup/<case>.ron` |

C1、C2 旧工程、C2 重排对应的 `<case>` 依次为 `C1`、`C2-legacy`、`C2-reorder`，`<project>` 依次为 `debug/editor-single/sandbox`、`debug/editor-single/legacy-catalog/sandbox`、`debug/editor-single/reordered/sandbox`。完整绝对参数、退出码、报告 SHA-256 及首帧采样均记录在 `debug/summary.json`。

- 汇总退出 0，Editor 和 Player 各 6 条无头子命令均退出 0。A1～A5 首轮加载／卸载为 Editor `8 → 13 → 8`、Player `7 → 12 → 7`。
- C1 和 C2 旧工程双端 Ready 进入 Outpost，C2 重排后双端 Ready 进入 Sanctum，启动前后清单指纹一致。Player 左上角／中心 RGB 为 Outpost `[15,31,61] / [36,127,255]`、Sanctum `[66,20,36] / [233,41,85]`。
- C4 双端收到缺失、禁用和损坏场景的预期错误，失败期间 Outpost 的 `onDestroy` 为 0，计数继续到 2。C5 切出时恰好执行一次 Outpost `onDestroy`，返回时计数清零。双端基础往返均各驻留 1 张纹理，共享纹理夹具 4 轮往返各驻留 2 张，Sanctum／Outpost 实体数恒为 7／11。C6 Stop 恢复 Outpost 编辑文档、未保存的 `GameObject_64`、脏标记和 1 层 Undo，Sanctum 实体无残留。
- Debug Editor 二进制 SHA-256 `048b81f2c646b02afc0c94f8fb163f5f715df99021595708357b3e00f6290f50`，Debug Player 二进制 SHA-256 `40bbe0879fc819d43b4f3bb876f8b2e9b163e30685b41da4c3cb2d7b2abc2327`。
- 源码基线 `50f0525099873a342b5306f9da00a55a63283af2`。验证时 Git blob 指纹为 Editor 入口 `12dc21cdca8bf1c0d1d6d4e83cd885240047a38c`、主脚本 `390b0c8436775c1f13de1fc899f5c78f0b977fcf`、启动辅助 `3539d129dfee4c85b72642959ff35a2fb14f37d1`、模拟测试 `08e58cc6d418846d5f5f9d26688f5d2b2e65a79d`。
- 原始证据位于 `tmp/docs-artifacts/task_393be20a/debug/`，包含 `summary.json`、`exit-code.txt`、各端探针报告、日志、Ready RON 与 Player PNG。汇总 SHA-256 `57d6ada56253b912525aa2de333c5aebcd250309ef7a107f80760186f0e19271`。
- `git diff --cached --check` 退出 0。交原单 `task_3a3aeb72` 复审。Release、打包 Player 与跨包回归待批次验证。
