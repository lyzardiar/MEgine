# task_d21e399e · 第 3 轮共享 Release 候选

Windows x86_64 MSVC Release 已冻结。指定的 `rewrite/v2` 提交为 `92e9e49b09e8b9963f34e18b61fb693235c19cfc`，构建前核对的远端主干为 `71e7566a0df5801893851499f9beeb5a4ee4ac0f`。指定提交是远端主干的祖先。换装 `9c142b7`、Animator `fafbbc4`、盒形扫掠 `02ed67e` 对指定提交的祖先检查均退出 0。

## 构建与冻结

- 受管队列在途记录、共享冻结目录及清单检索均未发现同 SHA 或同源码树的候选。通过 `git archive` 将固定提交导出至 `tmp/docs-artifacts/task_d21e399e/source-92e9e49/`，保留任务分支及业务源码原状。导出和解包均退出 0，`Cargo.toml` 与 `Cargo.lock` 的 Git blob 分别与指定提交逐项相符。
- 源码树为 `fb9f7f5f31ede6ec92d1bd13fd17297e6f9049c2`，`Cargo.lock` SHA-256 为 `409ae2d985ef132794c1cb53524617f948264a4442a92bbdd0194a8f9cff64fe`。沿用 `G:/work/github/MEgine/target`，以 `MENGINE_BUILD_ID` 标记完整提交。三端在同一次调用内编译，产物校验后同目录原子发布。
- 外层命令 `crew-build -- python -u -B tmp/docs-artifacts/task_d21e399e/freeze-release.py` 退出 0。内层命令 `cargo build --locked --offline --release --message-format=short --manifest-path tmp/docs-artifacts/task_d21e399e/source-92e9e49/Cargo.toml -p me-editor -p me-player -p me-cli` 退出 0。
- 外层受管票据等待 96.454 秒，内层 Cargo 票据等待 5.357 秒，均按票据创建至进入运行的时间计算。Cargo 报告实际 Release 编译 10 分 27 秒，内层 Cargo 调用总耗时 633.352 秒。编译日志有 Player 3 条、Editor 2 条未使用代码警告。

## 产物与实测

产物目录为 `G:/work/github/MEgine/tmp/shared-release-candidates/92e9e49/`。

| 相对文件 | SHA-256 |
| --- | --- |
| `me-editor.exe` | `be8490d725780af5a047bdaa7e4edac59ae904747d6adfb7a0e94ed04759afc2` |
| `me-player.exe` | `2ad744b1a3be1c35842d8c2ec8ca4c55377e0d8c8b35451a8efcd1639a2e0b58` |
| `me-cli.exe` | `9067837b5136856333be68d5c1dedd2e61be508e55d85d4dc59194cdf791c356` |
| `candidate.json` | `2a5ce2e646a4971dfceea1ad681ed83a6b90c2164e109d7626bb6fe0a15eda1a` |

三端 PE x64、内嵌完整提交字符串、冻结文件大小及独立 `Get-FileHash -Algorithm SHA256` 复核均通过。冻结产物 `me-player.exe --nographics --help` 和 `me-cli.exe --help` 均退出 0。本单冻结及校验无失败用例。原始证据位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_d21e399e/`，包含冻结脚本、队列票据、编译日志、退出状态与帮助输出。

## 下游交接

三个任务统一读取同一 `tmp/shared-release-candidates/92e9e49/candidate.json` 及同目录三端二进制。功能矩阵由对应原单验收，以下项目本单未执行。

| 原单 | 待执行范围 |
| --- | --- |
| `task_b381e379` | Animator 双端原始 trace、228／200 px 侧栏、Cook 拒绝和产物读取、Pause／Stop。通过后向 `task_e9f6337d` 交同候选与 F2／F4 trace。 |
| `task_898e2a3c` | 换装 SW-01～05，按原矩阵执行。由 `task_657f81f8` 沿用同一候选复核 SW-05 离屏视觉和交互。 |
| `task_2736f17b` | 按 `docs/designs/physics-2d.md` §8.3 复跑 `--verify-physics-2d`，再做 BC-01～05 双端对账和粒子查询回归。 |
