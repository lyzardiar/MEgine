# task_b5efec40 Inspector 共享控件候选验收

- 工作树候选源码：`91a47d2f21e7998b43556f29a6215b6ff6eb26fc`；包含整改提交 `da668dbd527b287541d705414c0c7ec9ddf2c937`。
- 核查时主工作区 `rewrite/v2` 为 `2d421ae0c49177977ebafa76242672263a151dce`，包含上述工作树提交。共享候选目录中均无对应 SHA。最新主干候选及 Editor 指纹尚未产生。
- 旧基线：`G:/work/github/MEgine/tmp/shared-release-candidates/c3a8a1b/candidate.json`；Editor SHA-256 `c9b5b9b50385339d677507963fd64475b25f21f79b97b3d32bc1f2e8190cd8b9`。该版本早于整改，仅作对照。
- 前帧及原始基线报告：`G:/work/github/MEgine/tmp/docs-artifacts/task_42fa76f2/`；包括 `transform-{368,200}.png`、`sprite-{368,200}.png`、`particles-{368,200}.png`、`particle-replay/summary.json` 和 `prefab-positive-control/summary.json`。

## 本次执行

| 项目 | 命令或结果 | 退出码 |
|---|---|---|
| 整改合入 | `git merge-base --is-ancestor da668dbd527b287541d705414c0c7ec9ddf2c937 HEAD` | 0 |
| 主干包含本工作树 | `git merge-base --is-ancestor 91a47d2f21e7998b43556f29a6215b6ff6eb26fc 2d421ae0c49177977ebafa76242672263a151dce` | 0 |
| Release 构建 | `cargo build --locked --release -p me-editor --bin me-editor --message-format=short`；受管队列排队期间发现主干前进，主动中断，未进入编译。日志 `tmp/docs-artifacts/task_b5efec40/release-build.log` | 中断，无构建退出码 |

未执行：INS-01 至 INS-07 的整改后布局树、交互回放、后帧及视觉判定；没有同 SHA Editor，不能用旧候选代替。此前上游记录的两处编译错误本次没有复现或确认修复。无本次测试失败判定。

## 后续复验

在包含最新主干的受管工作树先查找匹配源码、锁文件和 Windows x86_64 默认配置的共享候选；不存在时使用共享 target 执行 `cargo build --locked --release -p me-editor --bin me-editor --message-format=short`，冻结 `candidate.json` 和 Editor SHA-256。随后执行：

```powershell
cargo test --locked -q -p me-editor --bin me-editor inspector_shared_controls -- --nocapture
crew-build -- powershell -NoProfile -File scripts/replay-inspector-shared-controls.ps1 -Editor <候选Editor路径> -Output tmp/docs-artifacts/task_b5efec40/replay -ParticleReplay -PrefabReplay
```

抓帧为离屏、DPI 1.0、默认布局，三样本各使用 1600×900／368 px 与 873×900／200 px。记录各命令退出码、布局及交互结果、前后帧路径与哈希；脚本输出本身不能代替 INS-01 至 INS-07 的完整判定。
