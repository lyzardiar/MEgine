# task_e8bf94d0 · RawImage Inspector 共享 Release 复验

## 候选

源码 `da694aba79b20f5ec077c9f65a0a23a7ddf1ec0b` 包含 `c90ec36`、`7f3a96f1` 和 `5e35439c`，`git merge-base --is-ancestor <提交> HEAD` 均退出 0。核对时 `origin/rewrite/v2` 为 `e376d6f3a37b72411185b08fbae3da9507969c1a`。导航候选 `e33fbfaf` 缺少后两项，`3851378` 缺少 RawImage 修复；`git diff --name-only 3851378 HEAD -- . ':!docs' ':!*.md'` 列出六个 Editor 源文件差异，不能复用。

受管队列复用 `G:/work/github/MEgine/target` 执行 `cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short`，退出码 0。目标 `x86_64-pc-windows-msvc`、Release、默认特性；Cargo.lock SHA-256 为 `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`。本次仅构建验收所需 Editor。

- 冻结清单：`G:/work/github/MEgine/tmp/shared-release-candidates/da694ab/candidate.json`，SHA-256 `8942fa50a3767316f2b3265ceff07a8a4cedd565afd1364e19a7308759202d37`。
- Editor：同目录 `me-editor.exe`，SHA-256 `5944b95424b7973e9126c171e73ce717aa20fa892aad95f6814a9941f0ada6c0`。

## 命令与结果

```powershell
$out = 'tmp/docs-artifacts/task_e8bf94d0'
python -B scripts/replay-canvas-raw-image.py --out $out
$ed = 'G:/work/github/MEgine/tmp/shared-release-candidates/da694ab/me-editor.exe'
& $ed --nographics --verify-canvas-raw-image-authoring "$out/source" assets/scenes/full.mscene.ron "$out/ue" --ue
```

夹具生成和回放均退出 0；生成 21 个场景。`ue.json` 的 `failed_checks` 为空，SHA-256 `d7030c768b6619a5e5cbdf2b6acc3d8fa9c0d947947d868626e9291acc55a928`。共享证据目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_e8bf94d0/ue/`；包含 `inspector-360.png`、`inspector-200.png`、两档顶底原帧、Scene 和 Game 对照图，以及完整控件矩形、各探针坐标、Tab 序列与状态回执。日志为同级 `ue.log`。

| 验收项 | 实测结果 |
| --- | --- |
| RI-UE-01 布局与交互 | 360／200 px 各 10 个控件中心命中和 40 个边外 1 px 探针通过。Picker 矩形分别为 `(758,317,330,24)`、`(908,319,184,24)`；其余矩形及坐标见 `ue.json` 的 `evidence.inspector[].layout.hit_tests`。两档完整正反 Tab 和折叠跳过通过。正向顺序为 Picker、Locate、Clear、UV X/Y/W/H、Reset UV、Tint、Raycast；反向为其逆序。UV 编辑各改变 Game 2368 像素，Scene 选框保持稳定。 |
| RI-UE-02 资产状态 | 资产名、None、缺件、错误类型、长引用和坏 UV 的两档断言通过；重绑首帧显示新资产名并恢复 4 个 Game 样点。文字、提示及状态回执见 `evidence.states`。 |
| RI-UE-03 事务 | Prefab 还原前后覆盖实例变化 4096 像素，随源实例差异 0。Play 首帧和 Stop 后与作者帧差异均为 0，运行时变化 4096 像素。RON／BIN 双宽重开共 4 组通过。 |

本次未改业务源码。供 task_2ac3f212 使用同一候选和上述原帧进行视觉复审。
