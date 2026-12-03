# task_ad1bc98c · Player 2D 物理跨包真值

规格见 [固定步显示插值 §3、RI-03](../designs/rigidbody-2d-interpolation.md#3-显示层级相机与权威隔离) 和 [2D 物理 MVP §8.2–8.3](../designs/physics-2d.md#82-固定验收夹具assetsphysics-2d-mvp)。承接 `task_f5178fa2` 的 `f54cc054` 候选，补测该次 F0／36／90 抓帧所用的 `assets/physics-2d-mvp` 场景。源 RON 与前序候选所用文件的 SHA-256 一致。

## 变更与验证范围

- `crates/me-player/src/args.rs`、`main.rs` 接入 `--nographics --project COOKED_DIR --physics-2d-mvp-report JSON`，按 Cook 项目清单解析二进制启动场景，复用 Player 场景恢复和会话入口。
- `crates/me-player/src/physics_2d_mvp_report.rs` 在固定步物理写回后读取 Rapier 刚体和射线，使用既有逐步事件捕获，加上 Cook 场景路径、归档头和 BLAKE3。按场景稳定 ID 记录事件方向，核对零步帧和补步帧发布事件。每种插值模式各从 Cook 包重载两次，分别以单步帧和零步／双步组合帧驱动生产 `App::tick`。逐固定步比较同批四个回放，按 Editor 夹具的真值断言位姿、触发器和接触对。

## 复现命令

在任务工作树根目录执行。`$cli` 使用前序冻结的 Windows Cook 工具。证据目录为 `tmp/docs-artifacts/task_ad1bc98c/`，可给复跑选用新的目录。源清单为此任务隔离项目临时生成，启动场景指向仓库原样复制的 RON 和侧车。

```powershell
$p = 'tmp/docs-artifacts/task_ad1bc98c'
$source = Join-Path $p 'source'
$assets = Join-Path $source 'assets/physics-2d-mvp'
$cli = 'G:/work/github/MEgine/tmp/shared-release-candidates/f54cc054/me-cli.exe'
$player = Join-Path $env:CARGO_TARGET_DIR 'debug/me-player.exe'
New-Item -ItemType Directory -Force -Path $assets | Out-Null
Copy-Item -LiteralPath 'assets/physics-2d-mvp/scenes' -Destination $assets -Recurse
@'
(
    name: "Physics 2D MVP",
    engine_version: "2.0.0-alpha.0",
    template: Some(Canvas2D),
    startup_scene: "assets/physics-2d-mvp/scenes/Main.mscene.ron",
)
'@ | Set-Content -Encoding ascii -LiteralPath "$source/meproject.ron"
cargo build --locked --offline -p me-player --bin me-player --message-format=short
crew-build -- $cli build "$source" --target windows --out "$p/cooked"
& $player --nographics --project "$p/cooked" --physics-2d-mvp-report "$p/player-physics.json"
& $player --nographics --project "$source" --physics-2d-mvp-report "$p/rejected-ron.json"
```

## Cook 与前序对账

| 文件 | SHA-256 |
| --- | --- |
| `assets/physics-2d-mvp/scenes/Main.mscene.ron` | `2f7abf5aea146189f57a6b0416739ccebe1117d4c53c3af9be442d714490981d` |
| `source/meproject.ron` | `0bdf53ad9bf1d635dafc9d306896fb2d06685c1bed5783ada58e76fb1107d316` |
| `cooked/assets/physics-2d-mvp/scenes/Main.mscene.bin` | `1cb682a99385a5fc9241a83b678b05b8ded31d1fd584d00f4f96b5ef002324fe` |
| `cooked/build-manifest.ron` | `0f9e4ee06d930df7d4dbac83bee0fd260bb2634e0367d5bb79d415e43b6256b1` |
| `f54cc054/me-cli.exe` | `faee1cd9c42ab4602c2c8d8352b9eb4fbc9674a4adaab24e60cefbc921cd6b7c` |

Cook 退出 `0`，场景头为 `MSCENE49`，大小 `27,504` 字节。二进制 SHA-256 与前序 QA 的 `physics-cooked-retry` 场景一致。Cook 日志和输入／输出指纹见证据目录中的 `cook.log`、`cook.exit`、`cook-sha256.json`。

复用主工作区 `tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-f54cc054/` 中的 Editor／Player `trace.json`，定向复核 RI-03 的 `BufferedEvents`、`SolidContact`。两种模式共 4 个会话、18 个固定步的权威记录完全一致，Actor `2` 的射线 `toi=1.75`。Gate `3→2` 的触发 S2 Enter、S3 Exit，隔离碰撞 `4→5` 的 S3 Enter、S5 Exit 均与规格相符。对账退出 `0`，见 `prior-ri03-audit.json`。

## 本次 Player 实测

| 定向验证 | 退出码 | 结果 |
| --- | ---: | --- |
| `cargo build --locked --offline -p me-player --bin me-player --message-format=short` | 0 | 复用主工作区共享 Debug 缓存。首轮缺资源派生宏的 `bevy_ecs` 导入，退出 `1`，已修正并重编译。 |
| Player `--physics-2d-mvp-report` 加载 Cook 包 | 0 | 4 个会话、364 帧、360 固定步。插值模式与时间输入变化下，固定步位姿、射线及 28 条事件（每会话 7 条）完全一致。94 个零步帧均无事件，90 个双步帧的发布事件与子步缓冲一致。 |
| Player 同入口加载源 RON 工程 | 1 | 预期拒绝，诊断 `CookedSceneRequired`。 |
| `python -B "$p/audit-mvp.py" $p "$upstream/physics-editor.log"` | 0 | 与同夹具前序 Editor 值复核。`$upstream` 为上一节 `release-f54cc054` 目录。 |
| `git diff --cached --check` 与文档暂存区核对 | 0 | 暂存区文档只有本任务记录。 |

| 检查点 | Player 权威真值 |
| --- | --- |
| F0 | 落箱 `4` 在 `(-3, 3)`。固定射线命中落箱 `4`（`toi=1.0`）和地板 `2`（`toi=7.5`），排除落箱且包含传感器时首个命中 DropGate `3`（`toi=3.25`），三条法线均为 `(0,1)`。 |
| S36 | 落箱 `4` 在 `(-3, 1.221938)`，与 Editor 日志精度下的 `1.222` 一致。 |
| S90 | 落箱 `4` 在 `(-3, -2.500084)`，滑块 `5` 在 `(3.499998, -2.25)`，受推箱体 `6` 在 `(4.499961, -2.500032)`。三者对 Editor 的最大坐标差为 `1.01e-7` 世界单位。 |
| 碰撞事件 | S1 `2→5`、`2→6`，S10 `5→6`，S65 `2→4`，均为 CollisionEnter。 |
| 触发事件 | S31 DropGate `3→4` Enter，S53 同对 Exit，S58 Goal `7→5` Enter。Goal `7` 对箱体 `6` 无事件。 |

Player Debug EXE SHA-256 `ea21654f89a174f9ae28514ead54baf1594769d9f192d2c92f14423030203d94`，Cook 场景 BLAKE3 `c18986738a97c0d0ac008baf07d21f33811f31ea1247d6fbaf21a6f4bc6ef7ba`，`player-physics.json` SHA-256 `4f9487ab966af82b20005d8243da6ab55e5a22309cea91aa97239d6a9741cbe5`。主工作区 `tmp/docs-artifacts/task_ad1bc98c/` 保留报告、`exit-codes.json`、`mvp-audit.json`、复核脚本和日志。

待 QA 批次在正式 Release Player 候选复跑同一定向入口，并纳入原生回归。定向入口的参数单测随提交交付，本次通过实际二进制验证了 Cook 启动场景和 RON 拒绝路径。
