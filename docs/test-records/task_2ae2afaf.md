# task_2ae2afaf · Canvas 读屏 Windows Narrator 双端实测

## 本次复审

- **人工实测未执行。** `git ls-remote` 退出 `0`，上游 `origin/agentcrew/task_9dd47f47` 最新回执为 `61b84916259dfec7af6acc7f4680e890c4dbe6e6`，结论为机器验收未放行。上游任务档案与共享证据目录均无更新的完整放行回执。候选交接还缺同一冻结双端的剩余机器回归及等价性复用证据，包含动态组件变异、短／长密码与 IME 隐私负检、受影响焦点回归。
- 以 `Get-FileHash -Algorithm SHA256` 复核 `72995a9` 的候选清单、双端程序和 SR-05 原始报告，命令退出 `0`，指纹全部匹配。复用既有离屏证据。
- 本机检测到活动 Windows 控制台，Windows 10 Pro 22H2 `19045.6466`、Narrator 可执行文件版本 `10.0.19041.4522`。仍缺可由人工操作并听取语音的验收会话及采集结果。人工会话的系统与 Narrator 版本、语音语言和 DPI 待实测记录。
- 本任务变更路径为 `docs/test-records/task_2ae2afaf.md` 和 `docs/testing-batches.md`。从任务分支迁出 `c5f026d` 增加的专属条目，保持主干台账及上游条目原样。复审规格为 [读屏设计 §4～5](../designs/canvas-screen-reader.md#5-证据与交接)，共同输入为 [共享夹具真值](../../assets/canvas-screen-reader/repros/sr-truth.json)。

## 已有离屏证据

| Windows x64 Release | 双端结果 | 原始证据（仓库相对路径） |
| --- | --- | --- |
| `c9a1d58` | 两端退出 `0`。Editor SR-05 第 3 帧仍聚焦「音乐」，旧请求入队，第 4 帧开关累计回调 `1 → 2`。Player 第 3 帧焦点转到「音量」，旧请求返回 `unknown_target`，第 4 帧累计回调保持 `1`。 | `tmp/docs-artifacts/sr164-132908915989/receipt.json` 的 `scroll` 条目 |
| `72995a9054a8da13ca5c718a1e524702e811b3a7` | 同一夹具和滚动输入，双端退出 `0`，SR-05 滚动子场景通过。第 3 帧「音乐」离树、焦点转到「音量」、旧请求返回 `unknown_target`，第 4 帧松键零新增回调，累计保持 `1`。 | `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_2ae2afaf/release-72995a9-precheck/receipt.json` |

`72995a9` 的 Editor 实际构建来源 `559eb68721d52d0537ac71e551157ea2759cd017` 与候选仅差台账。离屏命令在回执的 `checks[].cwd` 和 `checks[].argv` 完整登记。Editor 使用 `crew-build -- <冻结 Editor> --nographics --mscene <主场景> --width 640 --height 360 --canvas-screen-reader-script <滚动 RON> --canvas-screen-reader-report <报告> --canvas-screen-reader-evidence`，Player 使用同一参数组，场景参数为 `--project . --scene <主场景>`。

| `72995a9` 证据 | SHA-256 |
| --- | --- |
| 候选清单 | `bb5e2588261e01b352bcf1381e8131dba8af5b3a35bc19cc117a9f891a65949b` |
| Editor | `633eff0e4370e1d22eaf268d8b3bf624c74d49fa8863bd64ad8d5ff4a81cb414` |
| Player | `2dd5d748c6a5796b01fe181ab00ad04305ebc415fbc66941722bc4d7af3bfd13` |
| 滚动复验回执 | `2a119aef1da2ca814d0eda4d4a7c5f4a8b9e735efeae06919afdac330cf20307` |

## 人工矩阵

收到机器放行回执和可听取语音的交互会话后，按 §5 对同一冻结候选和共享 Overlay 夹具逐端执行。每端记录程序 SHA-256、Windows／Narrator 版本、语音语言、DPI、操作、实际播报、事件计数和逐项判定。原始证据写入 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_2ae2afaf/`。离屏通过仅覆盖记录中的滚动用例，语音、真实焦点和密码隐私仍需人工验证。

| 操作及核对项 | Player 实际播报与判定 | Editor Game 实际播报与判定 |
| --- | --- | --- |
| 首焦和顺读「开始」「音乐」「音量」「昵称」，采集名称、角色、开关状态、数值、已提交文本及零回调 | 未执行 | 未执行 |
| 禁用「音乐」并遍历，采集不可用播报、焦点恢复和确认回调计数 | 未执行 | 未执行 |
| 聚焦「音乐」后裁切或隐藏，检查跳过、焦点恢复到「音量」、旧目标确认和松键零新增事件 | 未执行 | 未执行 |
| 分别确认「开始」「音乐」，每次核对单条对应事件及实际播报 | 未执行 | 未执行 |
| 调整「音量」，编辑并提交「昵称」，逐次核对值变、提交事件及实际播报 | 未执行 | 未执行 |
| 核对密码角色，检查短长密码、掩码、长度和 IME 组合文本均无泄漏 | 未执行 | 未执行 |
