# subtask_373bb3e3：Canvas EventTrigger 回放对账

候选提交 `70fbfe14c7843c6b40b164e9ad3d67abab5c8303`；Release，x86_64-pc-windows-msvc，default features，locked/offline。复用 `G:/work/github/MEgine/tmp/shared-release-candidates/70fbfe1/candidate.json` 和已有 Cook 包。未修改产品代码。

命令：`python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/verify-candidate.py replay ET-06 ET-07-focus-loss ET-07-player-first-frame ET-08`；退出码 0。逐项实际执行命令见下列各 case 的 `commands.jsonl`。

| 子例 | Editor 退出 / 真值 | Player 退出 / 真值 | 共享顺序 | result.json SHA-256 |
|---|---|---|---|---|
| ET-06-saved | 0 / 0 | 0 / 0 | 通过（0） | `3e2ba8be04b1578a6b95e4adbd1c9a5f09144eafdbc4d43316a4ff39c792facf` |
| ET-06-cooked | 不适用 | 0 / 0 | 不适用 | `64905bd3f079ee68c7ac6ffe365676712727055a1bb02317b0412202033996e1` |
| ET-06-missing | 0 / 0 | 0 / 0 | 通过（0） | `14fde5dec63575f286b068a222104ba988edef54191a4f7339a4a418f4d267af` |
| ET-06-legacy-ron | 0 / 0 | 0 / 0 | 通过（0） | `9d86d946beda21b39bf16625dfe238b583c4e31cc0475f72ad43af18c2bf9b3d` |
| ET-06-legacy-binary | 0 / 0 | 0 / 0 | 通过（0） | `36991cd76a49cac9f96cf89d41fc429cf1f0d0d6d87f0df5c21f79827b847f18` |
| ET-07-focus-loss | 0 / 0 | 0 / 0 | 通过（0） | `a49ea92b94aea87b32d52b92e8883c7c114622a127d48577b4ce94aaccb02c21` |
| ET-07-player-first-frame | 不适用 | 0 / 0 | 不适用 | `44d70fa779648cdf96e2d6ede23a5528b4a6e036b02ba90723c592793aeb5433` |
| ET-08 | 0 / 0 | 0 / 0 | 通过（0） | `091b956124eb772bf7b29bac5731f94cbbe5baf33bd91915db9631271efd2d16` |

所有适用独立真值和共享顺序对账均通过，首个差异：无。各 `result.json` 还登记逐端事件、路由和宿主报告 SHA-256；路径为 `G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/cases/<子例>/`，包含命令、输入、日志与报告。

实测细节：saved 双端和 cooked Player 的点击槽顺序为 S3（ID 3）、S1（ID 1）；missing 双端两次均保留 ID 3 并以 SlotMissing 跳过，ID 1 成功，替换后仍不接管。旧 RON 与二进制双端均无 Trigger 回调，原按钮 C 的 BuiltInAction 成功一次。焦点丢失双端记录一次 Host Cancel、Exit、Lost，重捕获后可再次点击；Player 默认首帧 C 获得焦点一次。ET-08 双端首次同步依次 A Exit、B Enter、A FocusLost，后两次同步无事件。

作者操作与 Editor 专属会话由父任务回执覆盖，本次未重复。风险：本记录仅覆盖上述八个运行子例；未重新构建或 Cook。原始产物保留在上述本地目录。
