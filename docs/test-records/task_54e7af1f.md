# task_54e7af1f：Animator 二维方向混合树验收

验收指定 Windows x86_64 Release 候选 `6bf8a3eece9a5ed891de11951177e576213c6b72`，清单 `G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/candidate.json`；当前工作树 HEAD `963886b764d3eb8eb52f37b350ac476f354335e9` 已推进，故结论仅适用于指定候选。复算 Editor `a8f64edd664855a2fb1d142e1de52ab7c5cf250db79659e64fdbe092a19ea97f`、Player `f28a6fcc7df76e2969b1683fa9e26719bba9243c564310c42dda1b5115fd7607`、CLI `fbd2184e6633deec9b81df53f0386448020413552aab70898b7f61bb6f85fd7a`，与清单一致。未更改业务源码，复用此前同候选原始证据；未重复构建。

原始证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_54e7af1f/`，下称 `E`；候选目录下称 `C`。双端实际采集命令、逐场景参数、作者事务命令及退出码详见 `docs/test-records/subtask_c979f365.md`：七个场景双端首跑和独立复跑共 28 次采集退出 0，每组 11 份轨迹、58 步；独立真值、实收事件、双端和复跑对账通过。对账复现：

```powershell
python -B scripts/verify-animator-blend-tree-2d.py "$E/directional/editor" "$E/directional/player" --identities scripts/animator-blend-tree-2d-directional-identities.json --editor-repeat "$E/directional/editor-repeat" --player-repeat "$E/directional/player-repeat"
& "$C/me-editor.exe" --nographics --project . --verify-animator-blend-tree-2d-directional-sidebar "$E/directional/sidebar"
```

作者事务两种宽度均退出 0：重复方向非法提交不改变文件及撤销深度，合法编辑、排序焦点、撤销重做、保存重开和 Play/Stop 检查通过。该字节不变断言仅覆盖重复方向。侧栏证据和同一 Editor 供 task_888034f9 使用。

Cook 正式包构建退出 0、4 张纹理；包内 Player 无图形运行 3 步退出 0。隔离 VFS 实际读取 W、C、Fallback 三组 Clip 及各自独立纹理，见 `cook/vfs-probe-final.log`。六个非法项（重复方向、零向量、非法参数绑定、缺 Clip、一维二维冲突、缺纹理）均按预期退出 1 并给出对应错误；复现 `crew-build -- python G:/work/github/MEgine/tmp/docs-artifacts/task_54e7af1f/cook/matrix.py`，具体输出见 `cook/matrix.json`。脚本改写其隔离项目并在结束时恢复。

旧组结果：BT1 双端采集、23 行及 4 个额外采样对账、旧作者入口均退出 0；事件控制组 13 场景及 Edit 检查通过；旧双状态与单 Clip 控制组 127 通过、0 失败、0 阻塞。回执在 `legacy/exits.txt`、`legacy/reconcile.log`、`legacy/events.log`、`legacy/controls/receipt.json`。控制组入口可使用 `python -B scripts/verify-animator-blend-2d.py --editor "$C/me-editor.exe" --player "$C/me-player.exe" --candidate 6bf8a3eece9a5ed891de11951177e576213c6b72 --out "$E/legacy/controls"`。定向 Cook 测试 3 项、旧控制器序列化 2 项均通过，命令退出 0，见 `legacy/cook-retry.log`、`legacy/old-key-retry.log`、`legacy/old-asset-retry.log` 和 `legacy/retry-exits.txt`。

失败及待测：本范围无失败；异采样率、最短弧及缺轨专项沿用上游 Debug 定向结果，不能宣称本 Release 轨迹单独证明；视觉复审由 task_888034f9 承接。原始结果及截图不提交 docs。
