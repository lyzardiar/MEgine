# subtask_861cdf72 — Input Actions Editor Release 复验

候选源码 6bf8a3eece9a5ed891de11951177e576213c6b72；工作树 HEAD d51ec5e305f798e70f324baf649c7e5be9f34fa9，git diff --name-only 仅两个 test-record 文件。免编译。Editor SHA-256 a8f64edd664855a2fb1d142e1de52ab7c5cf250db79659e64fdbe092a19ea97f。

工作目录为本任务工作树根目录，PowerShell 命令：
```powershell
& 'G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/me-editor.exe' --nographics --verify-input-actions 'G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/editor/1280x720' --capture-input-actions-ui --width 1280 --height 720 *> 'G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/editor/1280x720.log'
& 'G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/me-editor.exe' --nographics --verify-input-actions 'G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/editor/1024x768' --capture-input-actions-ui --width 1024 --height 768 *> 'G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/editor/1024x768.log'
```

两条命令退出码均为 1。IAB-01 和 IAB-12 作者态探针均 PASS：720×470 独立组列、双槽同排、建档编辑和场景隔离；200px 窄栏、122px 主钮、2px 倒计时条、冲突卡、192px picker、零重叠及中心命中、Enter/Space 防自录和作者态 Play/Stop 隔离。具体断言以 editor-authoring.txt 和对应源码为准。

两档均在 F01 失败，实际输出：`Editor input actions verification failed: F01 action_events: expected [("Gameplay/Jump", "Started")], got []`。断言位置 crates/me-editor/src/headless_input_actions.rs:90；运行采用的夹具 assets/input-action-bindings/repros/action-truth.ron:3。F01 失败后退出，F14–F18、监听超时、运行期冲突取消/互换/夺取、同帧防触发、覆盖重开/坏档、三级恢复及运行期 Play/Stop 沙箱链路均未执行，IAB-07、08、09、10、11 无法签收。IAB-10 的跨进程 Player 项另属 Player 验收范围。需修复 F01 后重跑两档并补齐上述项；不要将作者态独立检查扩大解释为运行期全链路通过。

证据均位于主仓 tmp/docs-artifacts/task_2d90962b/editor/；以下为相对该目录的原始帧、日志和回执 SHA-256：

- `1024x768.log` — `a50c6c709775f34a8001c65f84819498ced32170dfd8701463b03c7a1cfa0262`
- `1280x720.log` — `a2bc985b8545fb41175647f31f9bb819104eb9d415cc5c9d7c9a0407bad415f1`
- `1024x768/run-30380-1796525585201224300/editor-authoring.txt` — `8f091f86bc32bb236f190828f3c1d9f5a3c031bf9d00b178a1ef73f797725286`
- `1024x768/run-30380-1796525585201224300/input-actions.jsonl` — `73622401834253eed164b9bf3c50fe29aa8689a413e4b05109553efdc51bdebe`
- `1024x768/run-30380-1796525585201224300/iab-01/settings-wide-conflict.png` — `6e619911cea94d84f7752d0a3ccea333e048580f12f79a9cf70320c889e027b8`
- `1024x768/run-30380-1796525585201224300/iab-01/settings-wide.png` — `386ef6d3decd8e7ae05c0257a273e70842a2dbd39c4968e3eed46ba6c79d999e`
- `1024x768/run-30380-1796525585201224300/iab-12/dock-200-conflict.png` — `b999b81735ca00bf324d1980549f8db176f988ca8d72229ed2581e425e01bcb3`
- `1024x768/run-30380-1796525585201224300/iab-12/dock-200-listening.png` — `4cdde0d7f87fd470c0c7517853687db6471683767afcc2489ba03c81fcb620df`
- `1024x768/run-30380-1796525585201224300/iab-12/dock-200-picker.png` — `9691794de531f0d1cf8f3c2c9d9a02f3a136b9b80842dfa6629956ce7f446a50`
- `1280x720/run-5720-1796525576800215100/editor-authoring.txt` — `8f091f86bc32bb236f190828f3c1d9f5a3c031bf9d00b178a1ef73f797725286`
- `1280x720/run-5720-1796525576800215100/input-actions.jsonl` — `3450ce4318b4f2f113bdb0eaff22be66bc0f307fea4eda786d18056c357b7726`
- `1280x720/run-5720-1796525576800215100/iab-01/settings-wide-conflict.png` — `6e619911cea94d84f7752d0a3ccea333e048580f12f79a9cf70320c889e027b8`
- `1280x720/run-5720-1796525576800215100/iab-01/settings-wide.png` — `386ef6d3decd8e7ae05c0257a273e70842a2dbd39c4968e3eed46ba6c79d999e`
- `1280x720/run-5720-1796525576800215100/iab-12/dock-200-conflict.png` — `b999b81735ca00bf324d1980549f8db176f988ca8d72229ed2581e425e01bcb3`
- `1280x720/run-5720-1796525576800215100/iab-12/dock-200-listening.png` — `14cf0c42ec3196867d1ad0159689adee467ed93dce3aa3ddb4bb4ffba07eb2e7`
- `1280x720/run-5720-1796525576800215100/iab-12/dock-200-picker.png` — `9691794de531f0d1cf8f3c2c9d9a02f3a136b9b80842dfa6629956ce7f446a50`
