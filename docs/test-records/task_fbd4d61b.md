# task_fbd4d61b RuleTile 外观变体 Editor 作者入口

按 [功能规格 §4、RV-02／03／06](../designs/tilemap-rule-tile-variant.md) 和 [200 px Inspector §1～2](../designs/tilemap-rule-tile-variant-ue.md) 集成创建、Inspector、Palette、Scene 格诊断和真实输入探针。

## 集成范围

- 父分支 `12b33c5` 已包含 Inspector `f469920`、Palette／画笔 `f047631` 和作者探针 `09049e1`，三个祖先检查均退出 `0`。获批 UE `a83ce37`、共享解析 `6902dae`、夹具 `1293797` 均在同一祖先链。`git diff --quiet a83ce37 HEAD -- docs/designs/tilemap-rule-tile-variant-ue.md` 退出 `0`。
- `crates/me-editor/src/rule_tile_variant{.rs,/input.rs,/ui.rs,/tests.rs}` 与创建及输入路由实现独立草稿，按稳定 GUID 选基础、按 Sprite GUID 和切片 ID 选图、按稳定规则 ID 管理覆盖。Apply 发布快照，换基础整笔撤销，坏引用保留路径和原因。`crates/me-asset/src/rule_tile_variant.rs` 在原子写入前复核资产与侧车。
- `crates/me-editor/src/tile_palette*.rs`、`tile_brush*.rs`、`tile_brush_rule_preview/scene_cell.rs`、`canvas_preview.rs` 和 `inspector_tilemap.rs` 接入发布态默认图标、变体画笔、实际格匹配、姿态、取样与碰撞。画笔沿用场景历史的整笔事务。
- `crates/me-editor/src/headless_canvas/rule_tile_variant{.rs,/author.rs,/input.rs,/observations.rs}` 与现有离屏驱动共用生产输入。RV-06 同时检查活跃覆盖重开和删除基础 ID 10 后的休眠覆盖重开，核对原 SpriteKey、变体 GUID 和逻辑格仍在。

## 定向验证

- `python -B assets/tilemap-rule-tile-variant/tools/check_swatches.py` 退出 `0`。核对 8 个切片、2048 个 RGBA 像素、5 个格中心、4 个方向标记和 18 对资产／侧车。
- 两个本轮修改的 Rust 入口执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，解析退出 `0`。`git diff --check origin/rewrite/v2...HEAD` 和工作区差异检查退出 `0`。

```powershell
$env:ME_RULE_TILE_VARIANT_TEST_OUTPUT = 'G:/work/github/MEgine/tmp/docs-artifacts/tilemap-rule-tile-variant/task_fbd4d61b'
cargo test --locked --offline -q -p me-editor --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' -- headless_canvas::rule_tile_variant::author_input_replays --exact --ignored --nocapture
```

沿用子单验证过的两个依赖元数据配置和主工作区共享 `target/`。原始回执位于该目录的 `author-input.log`、`editor-authoring.json` 及各用例独立目录。

首次实跑退出 `101`。RV-03 和 RV-06 通过，RV-02 在从 Project 重新选择基础资产后，Ctrl+Z 未进入 Inspector 的资产历史，发布仍保留 ID 31。补入生产 Ctrl+3 聚焦和逐笔发布代际断言后重跑同一命令。首轮回执 `editor-authoring-first.json` SHA-256 `157b4dcc314307a73f3cdac53f047adeac3b59267820d9f018b80f482046af05`。

复跑退出 `0`，1 个定向测试通过，内含 RV-02／03／06 共 3 项通过、0 失败，运行 13.35 秒。

- RV-02 共 73 步。调序、删除 10、新建 31 后，逐笔 Undo 撤回配置、撤销新建、恢复原 ID 10，再恢复初始顺序和基准画面，分配器保留 `next_rule_id=32`。
- RV-03 共 45 步。核对 Palette 放置变体 GUID、接缝两块同步更新、远块修订保持及一次场景 Undo。回执包括基础旋转输出改变和原 GUID 路径移动。
- RV-06 共 148 步。880×640 下实测 Inspector 200 px，10 个操作的中心与 20 个边外点通过。覆盖 Apply 改青、Undo 恢复橙、Redo 恢复青，清除与换基础分别撤销；Play／Pause 禁止作者输入。活跃与休眠覆盖重开均保留稳定 ID、原切片引用、侧车 GUID 和已保存格身份。

`editor-authoring.json` SHA-256 `6fc79391cbdd52216fa5e58a42caa8b727e7643e971d658a4fa652966c59da0c`，`author-input.log` SHA-256 `8dd625d41973c6a598989428d0fe0e8d5c5a7cdee1404319e43b1c16d973df71`。夹具 `truth.json` SHA-256 `5641f7c752b1799d04d07ed38a2e2e61b1b996ae2b05d79680bf4aa3d8d53b0c`。

## 固定 Release 候选交接

`task_00181310` 从包含本任务和夹具的集成提交冻结 Editor／Player／CLI。作者探针最小正式命令如下，复用该候选完成 RV-01～07、Cook／独立包和回退负例。`task_dc95af7e` 继续用同一冻结 Editor 对账 RV-UE-01～03 的离屏画面与实际命中。

```powershell
& $editor --nographics --verify-rule-tile-variant tmp/docs-artifacts/tilemap-rule-tile-variant --rule-tile-variant-project assets/tilemap-rule-tile-variant
```
