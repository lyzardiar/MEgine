# task_dc95af7e RuleTile 外观变体冻结 Editor 离屏走查

## 判定

`4e0b94b` 的 200 px 作者操作、混铺朝向、图集换页及缺页回退、休眠行可读性通过。活跃槽最终取图需继续滚动，Palette 图标缺同场景整窗图，实际删除基础的 Editor 作者探针提前退出。当前修复版 Release 视觉门禁未通过。

| 范围 | 实测与证据 |
| --- | --- |
| §4、RV-06 · 200 px 操作区 | 原候选作者探针在 `880×640` 执行，Inspector 裁剪矩形 `[680,69,200,547]`。基础选择 `184×24`，默认槽及 ID 10 操作 `170×24`，Apply／Revert 各 `90×24`。离线复核七个代表控件的中心命中和两侧边外点。原探针 RV-02／03／06 共 3 组、266 步，退出 `0`，含点击、滚动、取消、撤销／重做、重开及只读验证。 |
| §4、RV-06 · 基础、覆盖及最终取图 | `cyan-applied-editor.png` 的 ID 10 槽显示青色覆盖，Slot Preview 标出基础 A、规则 10、优先级和蓝色基础缩略图。原生 UI 树保留 `From override`、青色最终切片和 `Source Sprite`，截图中 Final Sprite 已越过正文底部。Game 的 `(160,96)` 按 `Draft 橙 → Apply 青 → Undo 橙 → Redo 青` 变化。`reopened-dormant-editor.png` 的旧 ID 10、`Dormant · Rule missing`、青色作者引用和最终 `—` 均可辨。同帧 Game 回到紫色默认。 |
| §4 · Palette／Scene | RV-03 原生输入命中 V2 的 Palette 格，笔划写入 V2 自身 GUID，一次 Undo 擦回。拾取 `(0,0)` 得到 V 的 GUID；同一发布代际的 `scene-pick-editor.png` 和作者报告记录 `Scene Cell (0,0)`、基础 A、ID 10、`From override`、`Source Sprite`、姿态与 SolidCell。`tile_palette_assets.rs::set_variant_default` 从基础默认和覆盖解析 Palette 图源。`palette-ready` 只抓 Game，故 Palette 图标切片及颜色缺像素证据。 |
| RV-01 · 混铺朝向 | `initial-game.png` 的五中心为蓝／橙／橙／蓝／紫，两内侧黄标点均命中。前四格的实际规则均为 10，匹配和输出姿态为 `90/270/90/270` 顺时针，逻辑碰撞为 SolidCell；孤格 Default／None。对同候选 Player 初态重算 320×180 全帧 RGBA，最大通道差 `0`。 |
| RV-04 · 图集换页 | 复核合法初态、换页 Cook、移去已发布页三份 Editor Game 原图，320×180 整帧最大通道差均为 `0`，同一格的采样状态由 `Source Sprite` 到 `Atlas` 再到 `Source Sprite fallback`，规则 10 和逻辑碰撞 SolidCell 保留。原 QA 同候选 Player 的换页／缺页最大通道差均为 `0`。物理 MergedRects 的原探针列表全空，物理修订需在修复后的候选定向复验。 |
| RV-05 · 断链 | 缺橙时有状态检查点为蓝色／SolidCell，UI 树标出 `Missing override` 与 `Fallback · Base Sprite`；同路径异 GUID 及坏基础切片为洋红／None 并保留 V 的格 GUID，分别标出 `Missing base` 和 `Invalid base sprite`。三次故障注入作者过程均退出 `1`，上述数据来自已写出的初始检查点。真实删除基础时原作者入口因夹具文件不存在退出 `1`，没有格状态；替代 viewport 路由的合法对照也显示洋红，不能用于该判定。 |

## 整改与复验

1. `crates/me-editor/src/rule_tile_variant/ui.rs::reveal` 当前只让 `RuleTileVariant::preview_title` 进入正文。点击 ID 10 的 `Preview Slot` 后，在 200 px 栏首屏提供规则 ID、基础／覆盖／最终取图与来源的紧凑摘要，路径和完整 SpriteKey 仍可纵向查阅。复抓 `RV-06/cyan-applied-editor.png`，同时核对 `RV-06/reopened-dormant-editor.png` 的休眠状态与空最终图。
2. `crates/me-editor/src/headless_canvas/rule_tile_variant/author.rs::palette_seam` 的 `palette-ready` 用 `frame(..., false)`，仅保留 Game。补抓 Palette 打开并选中 V2 的整窗，采样 V2 默认红色图标并关联同一步输入命中的资产 GUID。再用 `scene-pick` 对照 V 的实际格取图，覆盖图标与格诊断两个入口。
3. 共享验证单冻结包含 `task_eb5a3a8a` 修订的同源 Windows x64 Release Editor／Player／CLI。对实际删除基础做合法／删除／恢复三态 Game 与 Inspector 同代际抓帧，核对格 GUID、占位及碰撞。补录真实 MergedRects 固定步结果。当前工作树 `9134540415b49b56a7e2736311610a9c01898b18` 与已查询的远端主干一致，查询未返回 `agentcrew/task_eb5a3a8a`。共享候选目录仅 `4e0b94b` 有清单，QA 另有较早的 `37385ac` 归档。

复跑旧冻结 Editor 的作者图和输入。`--rule-tile-variant-project` 换为 `prepare_cases.py --case missing-base` 生成的隔离项目即可复现旧探针退出 `1`；保留合法夹具作配对对照。图集换页／缺页和更新候选用第二条驱动命令。

```powershell
$shared = 'G:/work/github/MEgine/tmp'
$frozen = "$shared/shared-release-candidates/4e0b94b"
$out = 'tmp/docs-artifacts/tilemap-rule-tile-variant/task_dc95af7e'
& "$frozen/me-editor.exe" --nographics --verify-rule-tile-variant "$out/repro-author" --rule-tile-variant-project assets/tilemap-rule-tile-variant
crew-build -- python -B scripts/verify-rule-tile-variant.py --editor <Editor.exe> --player <Player.exe> --cli <CLI.exe> --candidate <candidate.json> --output "$out/repro-matrix"
```

## 指纹与执行范围

- Windows x64 Release `4e0b94ba5498ae9989ae8f7fb844c3d146deb871`。`tmp/shared-release-candidates/4e0b94b/candidate.json` SHA-256 `03c2fa35f80b4c3af26a04b3ea91d372ecffda0cceb470be08e0d1ee121e6742`，Editor SHA-256 `9aed2cd145356891f7c8e6b69050a8ff2b421d66992bcebcf550ca5356333198`。当前工作树 44 项夹具与清单指纹全部一致。五份派生作者报告的二进制 BLAKE3 与初态报告相同。
- QA 原件位于主工作区 `tmp/docs-artifacts/tilemap-rule-tile-variant/task_00181310/release-4e0b94b/`。`editor-author/editor-authoring.json` SHA-256 `84d4e4e56ea5cdadbcccc7f4386f91e7c91469eecc6b909d4dea36634697a326`。`rv-579dbbd5/replay-report.json` SHA-256 `e5bfe41118c97463682d56b405d72e0410e99e2a433208558ef49e96a3e56b34`，原全驱动退出 `1`。两张目测原图位于 `editor-author/editor-authoring-57876-1796267764548084500/RV-06/`，均为 `880×640`，分别为 136550 与 132637 字节。

| 原件 | SHA-256 |
| --- | --- |
| `cyan-applied-editor.png` | `2b813052ef4046bf59e19f1f3d682a930dc69710f30c47783f9dfeb108d363bb` |
| `reopened-dormant-editor.png` | `327f06c53f228a47079d92f413ba29baa3a0d84c0028684b79ce827ec47e516a` |
| `audit.json` | `5b3008d64a4687818a25463c855664a550070b072bd976a98080a8935b7f2e9a` |

- 本单 `python -X utf8 -B <共享证据目录>/audit.py G:/work/github/MEgine/tmp <输出>/audit.json` 实际退出 `0`，结果及脚本保存在主工作区 `tmp/docs-artifacts/tilemap-rule-tile-variant/task_dc95af7e/`。本轮复用现有 Release 原件，无新增构建或启动宿主。查阅功能／UE 规格、QA 测试记录、`rule_tile_variant/ui.rs`、`tile_palette_assets.rs` 及 `headless_canvas/rule_tile_variant/{author,observations}.rs`。仅提交本任务记录。
