# task_898e2a3c · 共享骨架与部件换装验收

**验收门禁失败，正式 SW-01～05 未执行。** 远端 `rewrite/v2` 为 `3c2fe2d4d9a5c9b9f44934af7eaa9f2f1426a26b`，树 `f7721901c04a7a752ab406ea8510623d5405f685`。`git merge-base --is-ancestor de44a60 3c2fe2d` 退出 0，确认换装原实现已合入。按制作人要求，正式候选须同时包含 Animator 冲突修复，由本单与 `task_b381e379` 共用。

## 合入门禁

`git merge-base --is-ancestor ebd1799 3c2fe2d` 退出 1。对 Animator 集成分支 `agentcrew/task_703245f4` 的头提交 `ebd1799bde540d5f8bd4404b5761f7cb9e7c775f` 执行 `git merge-tree --write-tree --name-only -X ignore-cr-at-eol 3c2fe2d ebd1799`，退出 1，报告两个内容冲突：

- `crates/me-editor/src/timeline_2d_actions.rs`
- `crates/me-scene/src/animation_2d/runtime.rs`

证据根为 `G:/work/github/MEgine/tmp/docs-artifacts/task_898e2a3c/`。`animator-merge-preflight.log` SHA-256 为 `b066b1d0b6ce10d6c1d071ee2175b486527c7885ccc43bae913abe8f96ae076f`。请制作人将冲突交回 Animator 合入任务，合入后以最新主干 SHA 搜索共享清单并核对源码树、锁文件、目标配置和三程序指纹。本轮没有冻结仅含换装的 Release，也没有修改业务源码。

## 实现前基线与定向证据

SW-04 的实现前主干为换装合入提交的第一父提交 `e7f8c3ee551912b420010b8d924fd4dbffcb5c3d`。分别对下列两个产物来源执行 `git diff --quiet <来源> e7f8c3e -- Cargo.toml Cargo.lock crates third_party assets/sprite-skinning-2d`，均退出 0。两个清单的目标均为 Windows x64 MSVC Release，锁文件 SHA-256 均为 `c71a8f58819b61df03a353ab898a53b3e68bd6253bb62f9e27e40866d8d34fb1`，实物与各自清单一致。

| 程序 | 共享目录和实际构建来源 | EXE SHA-256 |
| --- | --- | --- |
| Editor | `tmp/shared-release-candidates/b7a4f1a/`，`b7a4f1a5c0b026ea4beb08c5a6b8b1423c698267` | `a76aa38933cd33ebb24298dd040ca96d501ea5e9199079cd7d722a5b4a580619` |
| Player | `tmp/shared-release-candidates/e289dba/`，`e289dba195f960258453a41a5c92a13ebc9c58b0` | `fcd542f71be2c7f0801094ec9100f3fa3efc9251db3ddf42705e7d5606e81091` |

两个程序硬链接至证据根下的 `baseline/bin/`，本轮未编译。Editor 运行 `--nographics --verify-sprite-skinning-2d <输出>`，退出 0。Player 对隔离项目中的 `Bend.mscene.ron` 和 `PixelPerfect.mscene.ron` 使用 `--headless-capture` 和 `--sprite-skin-report`，5 次均退出 0。两端都在 Vulkan / AMD Radeon RX 6800 XT（vendor 4098，device 29631）抓到 Bend F0、F15、F30（320×180），以及 PixelPerfect F30（1280×720、1025×769）。完整参数、逐文件夹具 SHA-256、各帧 RGBA SHA-256 和适配器见 `baseline/baseline.json`，SHA-256 `8db8a6f4cf9199e2827a133ec6c24e36b14b55cfd7e5940ecf2680b1812933d2`。

`python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` 退出 0，7 对资产、3 组网格、6 帧探针，换装夹具 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。沿用 [task_f8195b11](task_f8195b11.md#本次定向验证) 的 Scene 25 项、Cook 1 项及 340／200 px Inspector 定向通过记录，均为前置证据。

## 正式用例状态

| 用例 | 本次结果与退出码 |
| --- | --- |
| SW-01 | 未启动，无退出码。待核对 Editor／Player 各 31 步、六帧、F14 排队、F15 生效、F16 拒绝。 |
| SW-02 | 未启动，无退出码。待跑未知类别、未知部件、其他骨架、缺切片、非法权重、重复类别及未启用损坏部件。 |
| SW-03 | 未启动，无退出码。待补跑曾遇 E0432 的正式 Release 作者回放，核对事务、保存重开及 GUID、Cook、历史解码、Stop 和再次 Play。 |
| SW-04 | 基线 Editor 1 次、Player 5 次均退出 0。候选对比及正式候选历史归档读取未启动，无退出码，尚无跨版本 RGBA 差异判定。 |
| SW-05 | 正式候选两档均未启动，无退出码。前置两档定向运行退出 0。正式 `inspect/`、`inspect-narrow/` 的 PNG 和 `steps.jsonl` 留待共享候选运行后交视觉复核任务。 |

Animator 合入后，若没有匹配产物，由 QA 在对应平台托管工作树用 PATH 中的 Cargo 及共享 `target/` 执行 `cargo build --release --locked --message-format=short -p me-cli -p me-editor -p me-player`，冻结到 `G:/work/github/MEgine/tmp/shared-release-candidates/<shortSha>/` 并登记 `candidate.json`。从对应候选仓库根目录运行下列命令，产出 `report.json` 及分项日志。基线参数填写实现前参考 SHA，两个程序的实际构建 SHA 见上表。

```powershell
crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/<shortSha> --commit <集成SHA> --baseline-dir G:/work/github/MEgine/tmp/docs-artifacts/task_898e2a3c/baseline/bin --baseline-commit e7f8c3ee551912b420010b8d924fd4dbffcb5c3d --output tmp/docs-artifacts/sprite-skinning-2d-swap/<runId>
```
