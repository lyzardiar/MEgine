# subtask_774453e6：2658920 导航 Cook 复核

候选源码 `2658920de3b5647c293e7beef41cc3e1601a8ad4`，Windows x64 Release 默认特性。冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/2658920/candidate.json` SHA-256 `8f0b8dc53d289bfe345cef3feb7feb9951009c090490e2dd87789d356d69973f`；实测 Editor `891332d0d8954e44a636290154206fc858d2b41c9e24749063d6f7f0117baec7`、Player `9d3ed3da3c21096de9ff1d7a7f262d52e8f9908f00a72ed80f37f198e012c206`、CLI `36833a3723653b131fc9a1b41ecd16d8d52627dbbe717b7e0bb7e6a1a80b5a70`，均与清单一致。

原始产物目录为本工作树 `tmp/docs-artifacts/subtask_774453e6/`，以下 `$d` 指其 `run` 子目录，`$c` 指上述候选目录。未修改产品代码。由于前单临时目录不在当前工作树，使用候选重新生成夹具和 Editor 基准：`$c/me-editor.exe --nographics --verify-static-navmesh-3d $d` 退出 0，日志 `editor.log`。该探针覆盖 N4-B2 的规定弧长 15.960767650 ± 0.0001 m 及止挡断言。

- `crew-build -- powershell -NoProfile -File tmp/docs-artifacts/subtask_774453e6/cook.ps1`：脚本使用候选 CLI 分别执行 `build $d/project[-n2-b|-n4-b2] --target windows --out $d/cooked-<case>`，N1、N2-B、N4-B2 各退出 0；复制 N1 项目并删除 `.navmesh.bin` 后同命令退出 3，`$d/cook-missing.log` 报 `NavMeshPreflightFailed`。单项日志为 `$d/cook-*.log`。
- `powershell -NoProfile -File tmp/docs-artifacts/subtask_774453e6/source.ps1` 和 `cooked.ps1`：候选 Player 对三个源／Cook 项目分别以离屏 128×96、N1/N2-B F190、N4-B2 F300 执行 query plan 和 state report；六次均退出 0。候选 Editor `--nographics --compare-static-navmesh-3d <editor-report> <player-report>` 六次退出 0，N1 九查询七帧、N2-B 一查询七帧、N4-B2 一查询八帧，最大位置误差 0 m、旋转误差 0 rad；日志 `$d/compare-*.log`。
- N2-B 源与 Cook 查询 `Unreachable`、`end_poly: None`、零折点；目标代理 F0/30/60/90/150/183/190 均 `Stopped` 且速度零。Cook 遥测 `$d/player-n2-b-cooked.ron` SHA-256 `ed8312bc0743c48e64f7a2be18eb7ee660891351bf128e27b339868e485f3b02`。
- N4-B2 Cook F300 为 `Arrived`、Partial，位置 `(9.3, 1.4901161e-8, 0)`，速度零；Editor 探针还验证 F301 止挡锁存。报告 `$d/player-n4-b2-cooked.ron` SHA-256 `72df5a7907cf3992ff23c2f98f208980cf2cf3eb3eb4e41e127473b921f96621`。
- 源与 Cook 分别在 1280×720、1024×768 的 F0/F90/F150/F190 离屏抓帧，16 次退出 0；各执行 `python scripts/check-static-navmesh-3d-pixels.py $d <player帧目录>` 均退出 0，P1～P6 合计各 92 项断言零失败。源 Game／Player 最大 RGB MAE 0.000056，Cook 最大 0，均 ≤0.002；日志 `$d/pixels-source.log`、`$d/pixels-cooked.log`，后者 SHA-256 `57513ddb6d00d9f5c5543b4aac63c412466324bf4cdecc863443cd28f9b5abc2`。像素结论限上述采样帧；Editor 探针另检查 Scene/Game P1/P6。

本子单指定范围通过，未发现缺陷；其他工位、全帧像素及 UI／平台验收不在本次覆盖范围。
