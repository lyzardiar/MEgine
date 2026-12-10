# task_753a7bcb · Canvas Image 透明像素命中

按 [AH-01～10](../designs/canvas-image-alpha-hit.md) 与 [AH-UE-01～07](../designs/canvas-image-alpha-hit-ue.md) 核对共享输入及作者入口。基线已有源 Alpha 采样、Mask 仲裁、图像候选逐层拾取、场景／Prefab 旧档迁移和作者事务。

- `assets/canvas-image-alpha-hit/` 增加 World 镜像、兄弟绘制排序、缺图完整点击和 Filled 五种零填充及未绘区域点击。Editor Game 与 Player 共用场景、事件、Alpha 真值和点击计数。夹具生成器保留既有资产 GUID。
- `crates/me-ui-bridge/src/canvas_alpha_hit_replay/fixture.rs` 接入 AH-08～10，并支持按事件修改填充配置及兄弟顺序。两端继续使用生产输入入口。
- `crates/me-editor/src/inspector_image_fill_actions.rs`、`crates/me-editor/src/menu_engine.rs` 将 Hit Shape 菜单限制在 Inspector 内，分别标记当前值和键盘焦点。
- `crates/me-editor/src/headless_canvas/image_alpha_hit_authoring.rs` 增加 360 px 横排、菜单边界和键盘焦点断言。保留 200 px 分行、阈值事务、缺图恢复、Prefab 覆盖和重开断言。作者回放嵌入同夹具纹理及侧车，冻结二进制可在构建工作树回收后复跑。

## 本次快速检查

证据保存在主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_753a7bcb/`。夹具清单 SHA-256 为 `b02eb218ffe647145a323bf4f0e2b3459b3cd11946ab8a94c9326d6cc78eacd3`。

| 命令或操作 | 实测 |
| --- | --- |
| `python scripts/generate-canvas-image-alpha-hit-fixture.py --stage-check` | 退出 0。10 用例、49 变体、606 步、39 对资产与侧车，暂存内容与生成内容一致 |
| `python scripts/generate-canvas-image-alpha-hit-fixture.py --check` | 集成 v17 修复后退出 0。10 用例、49 变体、606 步、39 对资产与侧车，清单指纹与既有记录一致 |
| `npm run check:asset-meta` 和 `git diff --cached --check` | 各退出 0 |
| 四个改动 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` | 各退出 0，解析通过 |
| 共享 Debug Editor 对基线夹具执行 `--nographics --verify-canvas-image-alpha-hit <目录> --project <基线夹具> --canvas-image-alpha-hit-case AH-01` 及 `AH-05` | 各退出 0。阈值边界、旧档、下层点击共 90 步。缩放、投影、祖先遮罩、独立控件共 64 步。报告在 `baseline-AH-01/` 和 `baseline-AH-05/` |
| 同一 Debug Editor 执行 `--nographics --verify-canvas-image-alpha-hit-authoring <目录>` | 退出 0。200 px 作者操作 6 组，包括缺图警告清除、Prefab 撤销、重做及保存重开。报告 BLAKE3 `e5727fb2382d64edc4928761af3b483685631d18de19ef08aab0b0f071f2db06`，见 `baseline-authoring/` |
| `python tmp/docs-artifacts/task_753a7bcb/baseline-adapter.py` 后在同一 Debug Editor 中回放 AH-05 槽位 | 各退出 0。新增 AH-08～10 的场景和真值经旧驱动回放 40 步，覆盖镜像、缺图、换序前后和全部 Filled 情形。适配脚本将换序和填充参数写进独立场景，动态编辑由候选复跑覆盖。报告 SHA-256 `44f8a47e99ab89dc53d0a69aecc19f4bad3e49851f823b6535a547b481ca7d60`，见 `baseline-AH-08-10-verified/` |
| 迁移修复前执行 `cargo run -q -p me-editor --message-format=short -- --nographics --verify-canvas-image-alpha-hit-authoring <报告目录>` | 退出 101。`crates/me-scene/src/format/legacy/v14/particle_v17.rs:64` 构造 `ParticleSystem2D` 缺少 `ring_buffer`（E0063）。日志 `editor-authoring.log` |
| 集成提交 `02283fd61388bf92fa9c329802110bcfdd94c46f` 执行 `cargo check -p me-editor --message-format=short` | 通过 PATH 中的受管 Cargo 复用共享 `target/`。退出 101。`me-scene` 已通过检查。首错为 `crates/me-ui-bridge/src/canvas.rs:21` 无法导入 `crate::canvas_script_layout`（E0432）。另有两处缺少同一模块、缺少 `me_script::ScriptCanvasLayoutRects`，以及 `canvas.rs:511` 的可变性不匹配。日志 `me-editor-check-post-v17.log`，SHA-256 `585d0d385e125073aee5143b89f79793f4c93d215b799e6fe41872325cc92c47` |
| 集成提交 `4fa8df3cfea254d6924e24d7f55dd5312762aa80` 执行 `cargo check -p me-editor --message-format=short` | 通过 PATH 中的受管 Cargo 复用共享 `target/`。`me-scene` 和 `me-ui-bridge` 通过，E0063 和 E0432 均未复现。Editor 退出 101，唯一编译错误为 `crates/me-editor/src/headless_particles_2d_script_emit/shared.rs:72:10` 的 `#[derive(Resource, Default)]` 无法解析 `bevy_ecs`（E0433）。日志 `me-editor-check-4fa8df3.log`，SHA-256 `345f2ab97d2f7059cb2c741a87cfe37a2606c4c1b64b2dd4e1c4cd26da6dd041` |
| 同一集成提交执行 `python scripts/generate-canvas-image-alpha-hit-fixture.py --check` | 退出 0。10 用例、49 场景、606 步和 39 对资产与侧车 |

共享 Debug Editor SHA-256 为 `ae135851f45fab704aca78707b703009f4b22e360ce51fc24942ab760af3fa98`。基线夹具来自 `git archive --format=zip f1a7616:assets/canvas-image-alpha-hit`。

`task_eb85095c` 和 `task_ec39786e` 的修复均已进入本次复验提交。Editor 编译门禁仍受粒子脚本探针阻塞。请制作人将 E0433 派给粒子脚本探针责任方，修复合入后用 `cargo check -p me-editor --message-format=short` 复验并记录退出码。

## 待批次验证

`task_e682bb58` 使用同一集成候选验证 360 px 作者操作和 Editor／Player 双端回放。新版菜单与 AH-09／10 动态编辑随该批次复验。下列命令使用 QA 冻结的候选二进制。

```powershell
$fixture = 'assets/canvas-image-alpha-hit'
$evidence = 'tmp/docs-artifacts/task_753a7bcb'
$editor = '<QA 候选目录>/me-editor.exe'
& $editor --nographics --verify-canvas-image-alpha-hit-authoring "$evidence/authoring"
if ($LASTEXITCODE) { throw "Authoring failed with exit code $LASTEXITCODE" }
foreach ($id in 'AH-01','AH-05','AH-08','AH-09','AH-10') {
    & $editor --nographics --verify-canvas-image-alpha-hit "$evidence/editor-$id" --project $fixture --canvas-image-alpha-hit-case $id
    if ($LASTEXITCODE) { throw "$id failed with exit code $LASTEXITCODE" }
}
```

双端批次用同一候选的 CLI Cook 夹具，Player 在 Cook 输出上执行 `--nographics --project <Cook 输出> --canvas-image-alpha-hit-report <目录>`。组合回归范围为 AH-01～10、Image Mask、Image Fill、捕获及 360／200 px 作者操作。保留报告和退出码，视觉取证可附 `--canvas-image-alpha-hit-capture`。
