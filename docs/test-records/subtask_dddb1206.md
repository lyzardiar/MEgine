# subtask_dddb1206：Canvas EventTrigger ET-01～03 验收

候选：`70fbfe14c7843c6b40b164e9ad3d67abab5c8303`，Release / x86_64-pc-windows-msvc。使用已冻结候选及已 Cook 包；未改代码、重建或重新 Cook。

命令：`python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/verify-candidate.py replay ET-01 ET-02 ET-03`；退出码 0。每例的输入、Editor、Editor 真值、Player、Player 真值、共享对账退出码均为 0，首个差异：无。

报告 SHA-256：两端事件 JSONL 在每个子例中相同。逐端实际命令及日志 SHA-256 见下述目录 `commands.jsonl`；完整报告、宿主和路由指纹见 `result.json`。

| 子例 | Editor / Player / 独立真值 / 共享顺序 | 每端有序记录数 | editor.jsonl / player.jsonl SHA-256 |
|---|---|---:|---|
| ET-01-blocked | 0 / 0 / 0 / 0 | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| ET-01-main | 0 / 0 / 0 / 0 | 20 | `1050de341eead21368673e0edcdc552d02d1e9c33dae991edf280cc4a83ddf11` |
| ET-01-unblocked | 0 / 0 / 0 / 0 | 6 | `6c820531cb7ec8cdcb093988f9c46273f8d648661374fd931bd072c39e91ced5` |
| ET-02-outside | 0 / 0 / 0 / 0 | 4 | `9ed0bb2f50c56a91898903862f5ad894cab0819eb701ba9ed08f646f7e053d63` |
| ET-02-return | 0 / 0 / 0 / 0 | 10 | `d5b14a9cd6b9d5a61125ebae89905524b67e73e65c7aa716a321b0147774e363` |
| ET-03-destroy | 0 / 0 / 0 / 0 | 3 | `654decd048e913c85aa9068fd94b7214a8bf7809484c2026477e289f6d22975a` |
| ET-03-disable | 0 / 0 / 0 / 0 | 5 | `43dc5c5a31be74831b8d6091547aea060d273a510486a8317c147d35abb1a531` |
| ET-03-scroll | 0 / 0 / 0 / 0 | 3 | `ff3dde33aac31d0c6cb91b61f75f81a2a423a4cc3a4b423a01be804c15b2c54b` |

记录包含脚本 attempt 与 success，因此每次成功回调对应两条记录；取消各一条。遮罩主例和挡板变体符合真值；ScrollCapture、停用及销毁后的 Release 均无点击，失效取消为 ReceiverInvalid。ET-03 停用有 Exit，销毁无 Exit。共享步内顺序与逐端真值均匹配。

证据根目录：`G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/cases/<case>/`；逐例 `commands.jsonl`、`result.json`、`editor.jsonl`、`player.jsonl`、`editor-truth.log`、`player-truth.log`、`shared-truth.log`。候选清单：`G:/work/github/MEgine/tmp/shared-release-candidates/70fbfe1/candidate.json`。

待测项：本子单范围内无；其他 ET 用例由其他任务验收。风险：此结论仅针对该冻结候选和固定夹具。
