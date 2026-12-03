# task_bae11565 · Canvas 文本溢出归档与 Inspector 作者入口

## 合流与实现

- 父分支保留归档提交 `8d09117325f9cffdbc6dce5ed426b76e4346f574` 和 Inspector／输入探针交付 `0d3e1a5ae7c06c8dd981514480f7cc9687daf358`。规格见 `docs/designs/canvas-text-overflow.md` §1、TO-01、TO-08 及 `docs/designs/canvas-text-overflow-ue.md` §1。
- 对齐主线 `a1625c67038c8db300f5d4ead6bf56781b966399`。LODGroup 已占用 `MSCENE42`，合流后的文本溢出写入 `MSCENE43`。`crates/me-scene/src/format/legacy/v42.rs` 保留 LODGroup 的旧布局，实体 67 个字段、场景 5 个字段和跳过快照 ID 的属性对照原写入器 `dd20b9f` 一致。V41 和以前的解码器补缺省溢出字段。相关变更位于 `crates/me-scene/src/format.rs`、`format/{binary,legacy}.rs` 和 `format/legacy/`。
- `crates/me-scene/src/{canvas,canvas_transaction,prefab_diff}.rs` 共用 `UiTextOverflow` 和 `CanvasComponentEdit::TextOverflow`，Legacy 规范为缺省值，Prefab 以 `ui_text.overflow` 记录字段差异。TO-01 继续使用真实 V41 写入器生成的 `crates/me-scene/tests/fixtures/canvas_text_overflow_v41.{ron,bin}`。
- `crates/me-editor/src/inspector_2d/text_overflow.rs` 提供 200 px Overflow 选择器，`crates/me-editor/src/headless_canvas/text_overflow_authoring.rs` 复用生产工作区的鼠标、滚轮和键盘路由，覆盖 TO-08 的实际命中和作者状态。

## 定向验证

共享 `target/` 由 Cargo 队列管理。证据保存在主工作区 `tmp/docs-artifacts/canvas-text-overflow/task_bae11565/`。

- 场景首轮 `cargo test --locked --offline -q -p me-scene --lib --test canvas_text_overflow_archive text_overflow` 退出 101。编译器引用的库缺少工作树已有的溢出接口，见 `scene.log`。复跑使用单包 `profile.test.package.me-scene.debug=0`，继续使用共享 `target/`。
- TO-08 首轮在当前合流工作树完成了 14 项观测，测得 200 px Inspector、184×24 px 值域、6 px 上裁交集，值域中心和箭头均命中选择器。运行退出 1，探针错误地要求鼠标移出时丢弃键盘预选。原始报告为 `editor-attempt-report.json`，最终探针改为真实菜单外点击并校验同一 Undo 深度。

## 下游批次

- QA 使用同提交原生 Editor／Player Release 候选执行 TO-01 的像素、行度量、链接和语义等值，以及 TO-08 的 Player 展示和链接回放。
- 视觉走查复用冻结 Editor 的 200 px 离屏抓帧及实际命中记录。
