# 735f657 Animator 隔离 Cooked Player VFS 复验

- 候选基线：`735f657157d098d1c9f01802586832e2d3abbc73`；Windows x64 Release，使用冻结 Editor、Player、CLI。清单 `G:/work/github/MEgine/tmp/shared-release-candidates/735f657/candidate.json` SHA-256 `46772f9126a3fc7acf8762dd66c7ce266c510ea38b2d6e0ce40babd1741fc884`；三程序 SHA-256 与清单一致。
- 验证范围：隔离夹具、Editor 轨迹、两案 Cook 和包内 Player VFS，以及缺专属 Sprite 的负例。没有代码改动。
- 输出根目录：`G:/work/github/MEgine/tmp/docs-artifacts/task_f1ad6e6e/735f657/cook`，以下 `$out` 指此目录；`$candidate` 指上述清单所在目录。

```powershell
python scripts/verify-animator-override-layer.py --prepare "$out/project"
& "$candidate/me-editor.exe" --nographics --verify-animator-override-layer "$out/editor" --project "$out/project"
python scripts/verify-animator-override-layer.py --check "$out/editor"
crew-build -- python scripts/verify-animator-override-layer.py --cooked "$candidate/me-cli.exe" "$out/project" "$out/out" "$out/editor"
```

- 上述四条命令依次退出 `0、0、0、0`；日志与退出码位于输出根目录。驱动回执 `out/cooked-comparison.json` SHA-256 `2c9c0f6694d5f5fcf8ea487cd0a66b147699b8c93f4db6a20d82e846519cbbcc`。
- `weight-0`：Cook 和隔离包内 Player 均退出 0；VFS 加载 `Weight0.mscene.bin`，轨迹与 Editor 相同。`out/weight-0/package-vfs.json` SHA-256 `a7b1661d0f57473869cc0d829cfd0604ca16e33f7cb01814ae6de6c3a374847d`。
- `override-transition`：Cook 和隔离包内 Player 均退出 0；VFS 加载 `Transition.mscene.bin`，轨迹与 Editor 相同。`out/override-transition/package-vfs.json` SHA-256 `f2151aa48fcfe51cbfb6088480e27f1929eda21f59db9e8cd1e5815dcfaddcd3`。
- 缺 `UpperFrames.png`：Cook 退出 3、Player 退出 1，均含 `Override Layer` 和缺失 Sprite 诊断，分别见 `out/weight-0/missing-cook.log`、`missing-sprite.log`。驱动删除包内 RON 场景后运行 Player；包为临时目录，运行结束后清理。
- 待测项：本任务范围内无。风险：结果只覆盖所列候选及两个夹具场景。
