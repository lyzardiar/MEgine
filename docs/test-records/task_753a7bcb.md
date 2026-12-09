# task_753a7bcb · Canvas Image 透明像素命中

按 [AH-01～10](../designs/canvas-image-alpha-hit.md) 与 [AH-UE-01～07](../designs/canvas-image-alpha-hit-ue.md) 核对共享输入及作者入口。基线已有源 Alpha 采样、Mask 仲裁、图像候选逐层拾取、场景／Prefab 旧档迁移和作者事务。

- `assets/canvas-image-alpha-hit/` 增加 World 镜像、兄弟绘制排序、缺图完整点击和 Filled 五种零填充及未绘区域点击。Editor Game 与 Player 共用场景、事件、Alpha 真值和点击计数。夹具生成器保留既有资产 GUID。
- `crates/me-ui-bridge/src/canvas_alpha_hit_replay/fixture.rs` 接入 AH-08～10，并支持按事件修改填充配置及兄弟顺序。两端继续使用生产输入入口。
- `crates/me-editor/src/inspector_image_fill_actions.rs`、`crates/me-editor/src/menu_engine.rs` 将 Hit Shape 菜单限制在 Inspector 内，分别标记当前值和键盘焦点。
- `crates/me-editor/src/headless_canvas/image_alpha_hit_authoring.rs` 增加 360 px 横排、菜单边界和键盘焦点断言。保留 200 px 分行、阈值事务、缺图恢复、Prefab 覆盖和重开断言。作者回放嵌入同夹具纹理及侧车，冻结二进制可在构建工作树回收后复跑。

## 本次快速检查

证据目录为 `tmp/docs-artifacts/task_753a7bcb/`。夹具清单 SHA-256 为 `b02eb218ffe647145a323bf4f0e2b3459b3cd11946ab8a94c9326d6cc78eacd3`。

| 命令或操作 | 实测 |
| --- | --- |
| `python scripts/generate-canvas-image-alpha-hit-fixture.py --stage-check` | 退出 0。10 用例、49 变体、606 步、39 对资产与侧车，暂存内容与生成内容一致 |
| `npm run check:asset-meta` 和 `git diff --cached --check` | 各退出 0 |
| 四个改动 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` | 各退出 0，解析通过 |
| 共享 Debug Editor 对基线夹具执行 `--nographics --verify-canvas-image-alpha-hit <目录> --project <基线夹具> --canvas-image-alpha-hit-case AH-01` 及 `AH-05` | 各退出 0。阈值边界、旧档、下层点击共 90 步。缩放、投影、祖先遮罩、独立控件共 64 步。报告在 `baseline-AH-01/` 和 `baseline-AH-05/` |
| 同一 Debug Editor 执行 `--nographics --verify-canvas-image-alpha-hit-authoring <目录>` | 退出 0。200 px 作者操作 6 组，包括缺图警告清除、Prefab 撤销、重做及保存重开。报告 BLAKE3 `e5727fb2382d64edc4928761af3b483685631d18de19ef08aab0b0f071f2db06`，见 `baseline-authoring/` |
| `python tmp/docs-artifacts/task_753a7bcb/baseline-adapter.py` 后在同一 Debug Editor 中回放 AH-05 槽位 | 各退出 0。新增 AH-08～10 的场景和真值经旧驱动回放 40 步，覆盖镜像、缺图、换序前后和全部 Filled 情形。适配脚本将换序和填充参数写进独立场景，动态编辑由候选复跑覆盖。报告 SHA-256 `44f8a47e99ab89dc53d0a69aecc19f4bad3e49851f823b6535a547b481ca7d60`，见 `baseline-AH-08-10-verified/` |
| 下列 `cargo run -q -p me-editor` 作者命令 | 退出 101。基线 `crates/me-scene/src/format/legacy/v14/particle_v17.rs:64` 构造 `ParticleSystem2D` 缺少 `ring_buffer`（E0063）。编译中止，候选 Editor 未生成，360 px 作者验证未执行。日志 `editor-authoring.log` |

共享 Debug Editor SHA-256 为 `ae135851f45fab704aca78707b703009f4b22e360ce51fc24942ab760af3fa98`。基线夹具来自 `git archive --format=zip f1a7616:assets/canvas-image-alpha-hit`。

## 候选复跑

粒子归档迁移的编译阻塞由制作人派程序修复。候选编译通过后复跑以下命令，确认新版菜单和 AH-09／10 的动态编辑。

```powershell
$fixture = 'assets/canvas-image-alpha-hit'
$evidence = 'tmp/docs-artifacts/task_753a7bcb'
cargo run -q -p me-editor --message-format=short -- --nographics --verify-canvas-image-alpha-hit-authoring "$evidence/authoring"
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
foreach ($id in 'AH-01','AH-05','AH-08','AH-09','AH-10') {
    & $editor --nographics --verify-canvas-image-alpha-hit "$evidence/editor-$id" --project $fixture --canvas-image-alpha-hit-case $id
    if ($LASTEXITCODE) { throw "$id failed with exit code $LASTEXITCODE" }
}
cargo test -q -p me-scene --lib image_alpha_tests
```

双端批次用同一候选的 CLI Cook 夹具，Player 在 Cook 输出上执行 `--nographics --project <Cook 输出> --canvas-image-alpha-hit-report <目录>`。组合回归范围为 AH-01～10、Image Mask、Image Fill、捕获及 360／200 px 作者操作。保留报告和退出码，视觉取证可附 `--canvas-image-alpha-hit-capture`。
