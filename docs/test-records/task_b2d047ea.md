# task_b2d047ea · Canvas 内联精灵与文本链接共用 Release 候选

## 候选与复用

签出 `3e7508a9bcbc7b14d8e3747add2a7e09e01ba6b4`，Git 树 `a82b87bcec38259e2a16219ae0766bb6be4ae698`。`git merge-base --is-ancestor` 确认 `4c9ea28` 和 `14ebe6f` 均已合入，两条命令退出 0。已有产物未覆盖两项前置，使用受管队列和主工作区共享 `target/` 一次构建三端。构建前后源码状态为空，Cargo 清单、锁文件、工具链和有效配置已登记。Windows x64 MSVC Release 使用 Rust 1.100.1、Thin LTO 和 16 个代码生成单元。构建和三端 `--engine-info` 均退出 `0`。

三端冻结在主工作区 `target/candidate-validation/3e7508a9bcbc7b14d8e3747add2a7e09e01ba6b4/windows-x64-release/`。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `98fc6554c29b80fa3663b3dde324e1f42e6f4a541d129f4f0ee74e51adbf7551` |
| `me-editor.exe` | `23d23b27e3352dbacd0d23b438691882f9240977b95016c24f6c05ea812d2de2` |
| `me-player.exe` | `02731f57a6d07c7e7549e0f4ea9129fe935529d2dbb5a03fcaa1ae18cd8e33d2` |
| `me-cli.exe` | `5c5ab86ff56e3994cb7e987d1e1e09933f6d0737d727e37fb87e006f031265fa` |
| `assets/canvas-text-inline-sprites/truth.json` | `b891d1847aa97d8294ad7a20b5a5393e579e222134d7b8557212eeff7456a04c` |
| `LinkMatrix.mscene.ron` | `6f980b18740e6e551a8c077d9494059be28eeb04df159ebe16781a9388e4bd66` |
| LK `MeTestLatin.ttf` | `5e8dc93d5afa9321b42ee6fda15f0b49cd8cd76ec8ddac02fd834d6928d9002e` |
| LK `MeTestCjk.ttf` | `77b14d0fc77412fa50470ad35729de235f716ebf8482c7c80bf8321bca5e4a5e` |
| IS `MeTestLatin.ttf` | `d35e372fb3021f90f8a600f5bb5d95a47ff9593550e14bb31048bac09d13ca5e` |
| IS `MeTestCjk.ttf` | `2029469d6b6571a21fec2801a2e477de21ec7bb01fff0ff63c793deb689fe276` |

## 结果

按 [文本链接 §4.1～4.3](../designs/canvas-text-links.md) 及 [内联精灵 §4～5](../designs/canvas-text-inline-sprites.md) 定向验收，使用 AMD Radeon RX 6800 XT／Vulkan 离屏运行。

| 项目 | 实测 |
| --- | --- |
| LK-01 | Editor／Player 在 1280×720、960×540 的两行常态、悬停、按压均为 `[61,185,255,255]`、`[141,220,255,255]`、`[41,128,209,255]`。悬停第一或第二分片，两行同步。`lore_north` 依次记录计数 `1／2／3`，祖先按钮为 `0`。 |
| LK-05 | 两端 1280×720、960×540 各有 `504／260` 个可见链接色像素，每个裁剪检查点在线下均无像素泄漏。可见部、半裁去除部、全裁行点击的新增链接事件分别为 `1／0／0`，祖先按钮为 `0`。 |
| 双端和字体负控 | Editor 固定字体探针退出 `0`，20 个检查点通过。Player 4 条正式离屏命令退出 `0`，20 个检查点通过。20 组同输入跨端全帧和真值点的最大通道差均为 `0 LSB`。Editor 缺 CJK 的隔离负控退出 `1` 并定位 `MeTestCjk.ttf` 缺失。 |
| Player 同会话 | `--verify-inline-sprite-player` 原生进程和官方驱动均退出 `0`。320×180、640×360 共 50 个检查点通过。IS-03 两档的三个独立分支父按钮计数均为 `0／1／0`。IS-05 的 mixed 和 link 各自记录资源代际 `1→2→3→4→5→6`，覆盖换页、源回退、缺片、恢复和错误 GUID。 |

定向范围是 LK-01／05 与普通工程的 Player IS 入口。完整 LK 剩余用例、Editor／Player IS 正式对账及独立 Cook 包验收由既有下游 `task_e2e29152`、`task_c7c42c8f`、`task_a4087fad` 使用同一候选接续。

## 命令、退出码与证据

`$qa` 指主工作区 `tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_b2d047ea/release-3e7508a`。从候选源码工作树执行。使用新的输出目录可完整复跑定向证据。

```powershell
crew-build -- python -B "$qa/freeze.py"
python -m pip install --disable-pip-version-check --target "$qa/python-deps" fonttools==4.69.1
$env:PYTHONPATH = "$qa/python-deps"
crew-build -- python -B "$qa/verify-directed.py" --output "$qa/directed-repro"
crew-build -- python -B "$qa/verify-directed.py" --output "$qa/directed-recheck" --reuse
```

`build-start.json`、`build-result.json` 和 `build.log` 记录实际 Cargo argv、配置、源码指纹及退出码。内部命令为 `cargo build --locked --offline --release -p me-editor -p me-player -p me-cli --message-format=json-render-diagnostics`，耗时 9 分 16 秒。`directed-recheck/acceptance.json` 记录实际 Editor、Player、夹具准备和审计命令，含工作目录、退出码、逐项像素、事件和资源报告。最终定向驱动退出 `0`，零失败。共享副本的 36 个夹具文件及 Player IS 的 50 帧已按回执重算 SHA-256。

首轮驱动因 `fontTools` 缺失及官方 Player 报告目录约束退出 `1`。将依赖装入证据目录、先在任务工作树采集官方报告再复制共享副本后，Editor LK 和 Player IS 通过。Player LK 首次仍因 RON RGB 定长数组使用列表而退出 `1`。改为元组后只重跑四条 Player LK 命令。原始日志和输入保存在 `directed/` 及 `directed-recheck/player-ron-error/`。

| 共享证据 | 相对 `$qa` 路径 | SHA-256 |
| --- | --- | --- |
| 最终回执 | `directed-recheck/acceptance.json` | `f0d806439750e4114f55bbccfa58ff78e7b8d18167b8b95e6941972ebc4fb186` |
| 定向驱动 | `verify-directed.py` | `e57ae3d4aeab209c54180c1bd88c673b74c594088a07d08405b34626058ca156` |
| Editor LK 原始报告 | `directed-recheck/editor-lk/editor-link-game.json` | `edade5e60cd7812893e5007b810248283a1c65941669c7983ee03bcbefe9050d` |
| Player IS 官方回执 | `directed-recheck/player-is/player.json` | `0c6077c24b929589d38b2e56940051fdfeb463ff6b0322c1487381a525246713` |
| Player IS 原始报告 | `directed-recheck/player-is/run/player-game-raw.json` | `ee65f36608379fe16276965f8c25e656292dc9e396c6dcb30988ecfa0454f4f8` |

`directed-recheck/fixtures/LK` 和 `directed-recheck/fixtures/IS` 提供冻结的输入副本，逐文件指纹在最终回执的 `published_fixtures`。需要变异时使用隔离副本。Git 只提交本验收记录。
