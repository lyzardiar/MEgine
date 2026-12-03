# task_bae11565 · Canvas 文本溢出归档与 Inspector 作者入口

## 合流与实现

- 父分支保留归档提交 `8d09117325f9cffdbc6dce5ed426b76e4346f574` 和 Inspector／输入探针交付 `0d3e1a5ae7c06c8dd981514480f7cc9687daf358`。规格见 `docs/designs/canvas-text-overflow.md` §1、TO-01、TO-08 及 `docs/designs/canvas-text-overflow-ue.md` §1。
- 对齐主线 `a1625c67038c8db300f5d4ead6bf56781b966399`。LODGroup 已占用 `MSCENE42`，合流后的文本溢出写入 `MSCENE43`。`crates/me-scene/src/format/legacy/v42.rs` 保留 LODGroup 的旧布局，实体 67 个字段、场景 5 个字段和跳过快照 ID 的属性对照原写入器 `dd20b9f` 一致。V41 和以前的解码器补缺省溢出字段。相关变更位于 `crates/me-scene/src/format.rs`、`format/{binary,legacy}.rs` 和 `format/legacy/`。
- `crates/me-scene/src/{canvas,canvas_transaction,prefab_diff}.rs` 共用 `UiTextOverflow` 和 `CanvasComponentEdit::TextOverflow`，Legacy 规范为缺省值，Prefab 以 `ui_text.overflow` 记录字段差异。TO-01 继续使用真实 V41 写入器生成的 `crates/me-scene/tests/fixtures/canvas_text_overflow_v41.{ron,bin}`。
- `crates/me-editor/src/inspector_2d/text_overflow.rs` 提供 200 px Overflow 选择器，`crates/me-editor/src/headless_canvas/text_overflow_authoring.rs` 复用生产工作区的鼠标、滚轮和键盘路由，覆盖 TO-08 的实际命中和作者状态。

## 定向验证

共享 `target/` 由 Cargo 队列管理。证据保存在主工作区 `tmp/docs-artifacts/canvas-text-overflow/task_bae11565/`。

- 场景首轮 `cargo test --locked --offline -q -p me-scene --lib --test canvas_text_overflow_archive text_overflow` 退出 101。编译器引用的库缺少工作树已有的溢出接口，见 `scene.log`。复跑使用单包 `profile.test.package.me-scene.debug=0`，继续使用共享 `target/`。
- 合流候选 `e556e1df63fa189c7bb7b519da2e200b7f8809ae` 执行 `cargo test --locked --offline -q -p me-scene --config profile.test.package.me-scene.debug=0 --lib --test canvas_text_overflow_archive text_overflow`，1 项单元测试和 4 项集成测试通过，0 项失败，退出 0。覆盖 V42 LOD 成员引用、V41／旧 RON 的 Legacy 默认、新档重开、Prefab 字段应用、复制、Play 和 Undo／Redo。`scene-retry.log` SHA-256 为 `798c2e467b0036508dfe60bf7743ffc7c593e800598dfeb5f9655a5da37a4a9d`。
- TO-08 首轮在当前合流工作树完成了 14 项观测，测得 200 px Inspector、184×24 px 值域、6 px 上裁交集，值域中心和箭头均命中选择器。运行退出 1，探针错误地要求鼠标移出时丢弃键盘预选。原始报告为 `editor-attempt-report.json`，最终探针改为真实菜单外点击并校验同一 Undo 深度。
- 合流候选执行 `cargo run --locked --offline -q -p me-editor -- --nographics --verify-canvas-text-overflow-authoring tmp/docs-artifacts/canvas-text-overflow/task_bae11565`，退出 0，报告包含 33 条观测和 8 张离屏帧。Esc、菜单外点击和同值选择的 Undo 增量均为 0；Clip／Ellipsis 各增加一笔。保存重开保留 Ellipsis、源文本、字体、链接回调、内联绑定及矩形，前后 Game RGBA BLAKE3 均为 `ad9f514d8ceea18e8912e1339ac4bc70c28e81b978ac73b7a0912a547d914fde`。Play／Pause 显示运行时 Ellipsis 且只读，Stop 恢复作者 Clip、文本、绑定、尺寸及 Undo 深度 1。
- `editor-authoring-report.json` SHA-256 为 `a3ca2b8281b51811fb4c8c4668e50161871afc159dfea3ec6bcadce558164827`，BLAKE3 为 `1ad2316e7fabfa161e6821f6a76bbab20f30bfdfcdcd11e667fe93146ffba172`。同目录的 `editor-retry.log` 与 `editor-retry-exit-code.txt` 保存最终执行证据。
- 暂存差异检查与提交门禁通过。对主线 `aa7b596ba18a124db6f02a3636fceee42008fb2a` 的 `git merge-tree --write-tree --name-only HEAD origin/rewrite/v2` 合入预检退出 0。

## 下游批次

- QA 使用同提交原生 Editor／Player Release 候选执行 TO-01 的像素、行度量、链接和语义等值，以及 TO-08 的 Player 展示和链接回放。
- 视觉走查复用冻结 Editor 的 200 px 离屏抓帧及实际命中记录。
