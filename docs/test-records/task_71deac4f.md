# task_71deac4f 胶囊扫掠源／Cook 对账

- 范围：规格 `docs/designs/physics-2d-capsule-cast-round3.md` §3–4，CC-01～08，F0 与固定步 1～3；不修改业务代码。共享 Release 候选 `2658920de3b5647c293e7beef41cc3e1601a8ad4`，目标 `x86_64-pc-windows-msvc`、release、locked、offline、default features。候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/2658920/candidate.json` SHA-256 `8f0b8dc53d289bfe345cef3feb7feb9951009c090490e2dd87789d356d69973f`。
- Editor SHA-256 `891332d0d8954e44a636290154206fc858d2b41c9e24749063d6f7f0117baec7`；Player `9d3ed3da3c21096de9ff1d7a7f262d52e8f9908f00a72ed80f37f198e012c206`；CLI `36833a3723653b131fc9a1b41ecd16d8d52627dbbe717b7e0bb7e6a1a80b5a70`。Cook 包 `capsule-cooked-task_60943c2a/` 内 Player 指纹相同。源夹具及包逐文件清单见 `G:/work/github/MEgine/tmp/docs-artifacts/task_60943c2a/cook-retry-inventory.json`，SHA-256 `9abf76010a4280fda32a790c775cc82f4031d634e3bdbf2ffa9665a0bcbcaf5e`；本次核对五个源文件及包原有八个文件指纹一致。

复现时令 `$base='G:/work/github/MEgine/tmp/shared-release-candidates/2658920'`、`$out='G:/work/github/MEgine/tmp/docs-artifacts/task_71deac4f'`，源项目为本工作树的 `assets/physics-2d-capsule-cast`：

```powershell
& "$base/me-editor.exe" --nographics --verify-physics-2d-capsule-cast "$out/editor" --capsule-cast-project "$PWD/assets/physics-2d-capsule-cast"
& "$base/capsule-cooked-task_60943c2a/me-player.exe" --nographics --verify-physics-2d-capsule-cast "$out/player" --capsule-cast-project "$base/capsule-cooked-task_60943c2a"
python scripts/verify-physics-2d-capsule-cast.py "$out/editor/capsule-cast-2d.json" "$out/player/capsule-cast-2d.json"
```

Editor、Player、对账分别退出 **0**；各 32/32 用例通过，324 个有序样本匹配。对账器校验阶段、步号、实体名、stable_id、传感器、空命中及数值容差；脚本夹具对几何预期判定，固定步距离为 3.5、4.5、5.5、6.5。两份回执 SHA-256 均为 `c2b7eaa7a40033ced32bdd5418fb72eafce06858bb0250e00a195b27abbef34f`。日志及回执位于 `$out/editor.log`、`$out/player.log`、`$out/editor/`、`$out/player/`。

独立资源检查：复制 Cook 包至 `%TEMP%/megine-task-71deac4f-cook`，删除副本 `assets/scenes/Main.mscene.ron`，以副本为工作目录及 `--capsule-cast-project`，执行同一 Player 命令，输出 `$out/isolated`；退出 **0**，对账退出 **0**，回执指纹同上。构建清单和项目启动场景均指向 `assets/scenes/Main.mscene.bin`。再将副本中 `assets/scripts/CapsuleCastChecks.js` 暂时改名并运行至 `$out/missing-script`：按预期退出 **1**，报告脚本 GUID 缺失、0 个用例，随后已恢复副本脚本。该负向检查验证包内脚本资源必需；日志与回执分别为 `$out/isolated.log`、`$out/missing-script.log` 及对应目录。

待测项：本单无；CC-R 独立回归由 task_cf051cc7 执行。风险：隔离检查使用独立目录及资源缺失负向验证，未对操作系统文件访问实施沙箱封锁。
