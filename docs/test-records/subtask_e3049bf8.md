# subtask_e3049bf8 复合碰撞体 2D 双端验收驱动与对账

## 变更

- `scripts/verify-composite-collider-2d.py` 读取候选清单并核对 Release 配置、提交和双端二进制 SHA-256。依次执行 Editor 和 Player 的 `--nographics --verify-composite-collider-2d`，以 `--composite-collider-saved-ron` 和 `--composite-collider-saved-bin` 传入 Editor 原始保存路径，校验 Player 暂存件和原件的 SHA-256。`--candidate` 默认取 Editor 旁的 `candidate.json`，`--capture` 透传 `--composite-collider-capture`。
- CO-01～06 对账以用例、变体、检查点和固定步索引。稳定实体 ID、布尔值、事件及计数精确对比，位置、面积和 TOI 使用 `1e-4` 容差，轴向法线按规格验收。句柄编号在各端验证有效性，跨端比较其稳定归属。CO-07 对账新档 F0、缺失归组、旧 RON／`MSCENE41` 的查询与事件，以及 Tilemap 分块和独立槽归属。
- 每次运行在 `tmp/docs-artifacts/composite-collider-2d/run-*/` 保留 `receipt.json`、子进程日志及探针产物。汇总包含输入、回执和抓帧 SHA-256、子进程退出码、实际命令和新目录复跑命令。`co-runtime/` 和探针直接在主机输出目录写入的回执均可读取，同时出现两份会报异常。

## 本次验证

- `python -B scripts/test-composite-collider-2d-driver.py -q` 退出 `0`。4 个测试全部通过，覆盖 10 个合成 CLI 场景及两种运行时回执字段布局。成功链路检查原始 CRLF RON 和二进制字节透传。故障场景覆盖缺用例、缺 F0、CO-01 断步、证据缺字段、双端偏差、两端共同偏离真值、旧句柄证据缺失、Player 暂存字节改变及子进程退出 `7`。各故障均写出非零验收汇总。
- `python -B scripts/verify-composite-collider-2d.py --help` 与 `git diff --cached --check` 退出 `0`。合成回执写入上面的产物树内并由测试自动清理。

## 集成批次

- `task_a8ed49a2` 使用同一提交的 Release Editor／Player，以及同时写出两端 runtime 回执、`editor-author-receipt.json` 和 `player-archive-receipt.json` 的已集成入口。
- 复跑 `crew-build -- python scripts/verify-composite-collider-2d.py --editor <Editor.exe> --player <Player.exe> --candidate <candidate.json> --output tmp/docs-artifacts/composite-collider-2d`。视觉任务可追加 `--capture`。正式双端、跨包回归及视觉验收留待各自批次。
