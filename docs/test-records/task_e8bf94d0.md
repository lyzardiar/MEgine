# task_e8bf94d0 · RawImage Inspector 共享 Release 复验

## 候选核对

工作树源码 `ec2fbb6085bc2cfa43aba261302d645402690885` 包含 `c90ec36`、`7f3a96f1` 和 `5e35439c`：分别执行 `git merge-base --is-ancestor <提交> HEAD`，退出码均为 0。核对时 `origin/rewrite/v2` 为 `35136de2abb3e12b8db41807f030dd4621dd4684`。

导航任务的 `G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/candidate.json` 所列源码包含 `c90ec36`，不包含 `7f3a96f1` 和 `5e35439c`。`G:/work/github/MEgine/tmp/shared-release-candidates/3851378/candidate.json` 所列源码包含前两项，不包含 `5e35439c`。`git diff --name-only 3851378 HEAD -- . ':!docs' ':!*.md'` 显示六个 Editor 源文件有差异，故不能复用。3851378 Editor 的实测 SHA-256 为 `d4a151d0b4e568e874c077563dfbc184cf47676873762354e4b229fadcbb2f17`，与其清单一致；当前 Cargo.lock SHA-256 为 `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`。

## 执行结果

- `python -B scripts/replay-canvas-raw-image.py --out tmp/docs-artifacts/task_e8bf94d0`：退出码 0，生成 21 个场景，路径为 `tmp/docs-artifacts/task_e8bf94d0/source`。
- `cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short`：受管队列提示等待前置编译释放锁，等待约 14 分钟仍未输出编译结果；人工中断，进程退出码 1。未生成本次冻结清单和 Editor 指纹。
- RI-UE-01～03 未执行：360／200 px 原帧和控件矩形、正反 Tab、边外 1 px、重绑同帧、Prefab 与 Play／Stop Game 对照均无本次 Release 回执。上游 Debug 结果不能代替本次 Release 结果。

## 后续复现

在相同源码和共享缓存下通过受管队列完成上述构建，冻结二进制并记录 SHA-256、目标配置和 `candidate.json`。然后执行：

```powershell
$out = 'tmp/docs-artifacts/task_e8bf94d0'
& $ed --nographics --verify-canvas-raw-image-authoring "$out/source" assets/scenes/full.mscene.ron "$out/ue" --ue
```

记录退出码、`ue/ue.json` 指纹、逐项回执及两档原帧路径，再交 task_2ac3f212 复审。本记录不含业务源码变更。
