# subtask_6c60e640 · Canvas 文本溢出生产绘制、链接与语义

## 实现

- `crates/me-ui-bridge/src/{canvas,canvas_font,canvas_text_links}.rs` 在完成 Canvas 轴和位置求解后发布显式模式的 `CanvasVisibleText`。报告线可用 `CanvasFrame::text_overflow(entity)` 读取生产整形坐标，沿用 `text_link_segments`、`inline_sprite_probes` 及 CanvasA11y。旧的固有测量继续供 ContentSizeFitter 使用。
- `crates/me-ui-bridge/src/{canvas_draw,canvas_mask}.rs`、`canvas_draw/effects.rs` 及 `crates/me-ui/src/{rich_text,text/overflow,text/rich}.rs` 共用快照和文本裁剪。显式模式允许正面积的小数文本框。尾标记采用正文色和组 Alpha，链接笔画沿同一帧保留的源范围着色。
- `crates/me-ui-bridge/src/canvas_a11y/semantics.rs` 按相同的文本框、祖先裁剪、视口和遮罩判断显式标签可见性。可见标签读完整逻辑文案和内联 alt，全裁后走现有命名回退。
- `crates/me-ui-bridge/src/canvas_inline_sprites/{tests,overflow_tests}.rs` 复用原离屏验收场景、固定字体及透明孔 Sprite，覆盖 TO-04～07。测试临时扩展固定字体 cmap，希伯来字母使用同宽测试字形，省略号采用测试句点轮廓。离屏画面在内存中采样。

## 定向验证

命令与证据记录在 `tmp/docs-artifacts/canvas-text-overflow/subtask_6c60e640/`，构建复用主工作区的共享 `target/`。

- `cargo check --locked --offline -p me-ui-bridge --message-format=short` 首轮退出 101，`CanvasTextGeometry` 缺少 `Debug` 派生。补齐后，单包定向测试完成编译并启动离屏用例。
- `cargo test --locked --offline -q -p me-ui-bridge --lib text_overflow_to -- --test-threads=1` 首轮 2 项通过、2 项失败，退出 101。TO-04、TO-05／07 通过，TO-06 的亚像素取样和投影夹具需复跑。修正用例为窄行／窄列扫查，并显式绑定 ScreenSpaceCamera 的相机。
- `cargo test --locked --offline -q -p me-ui-bridge --lib text_overflow_to06 -- --test-threads=1` 退出 101，旋转 Camera／WorldSpace 和祖先遮罩用例通过。另一用例的 0.75 px 窄列通过，窄行夹具中原字形墨迹未与文本框相交。最终用例用跨过窄行的内联 Sprite 测像素、链接和 alt。
- 候选 `7478e687ac595a59693d9b11cee401f6081c7b06` 复跑 `cargo test --locked --offline -q -p me-ui-bridge --lib text_overflow_to -- --test-threads=1`，4 项通过，0 项失败，退出 0。`final.log` SHA-256 为 `00e5b04fe7833487134b9b0103ce4c73a5b067550d91f57f7c1aae31cf238203`。
- TO-04 实测 RTL 片段 `[70,80)`、`[90,100)` 各派发一次，间隔与标记零点击。标记使用正文色和 0.75 组 Alpha，标记和段间下方保持背景。TO-05／07 的 Sprite 透明孔显示背景且命中，收缩派发一次 `ClippedOrMovedOut`，恢复后旧 Release 零链接点击，新手势一次。仅标记可见时读出完整文案及 alt，全裁退回控件名。TO-06 验证多行高度、未省略固有行数、旋转 Camera／WorldSpace 及祖先图像遮罩。0.75 px 宽字形和 0.75 px 高 Sprite 均断言框内出图、邻接外点无像素、半开链接边界和有效标签。
- 差异检查和提交门禁通过。对 `rewrite/v2` 的 `fbf1f5c06ad1839d602141f8e29d1590070f2e50` 合入预检退出 0。最终日志及诊断已同步至主工作区同名证据目录。

## 待批次验证

同提交 Editor／Player Release 候选、完整字体真值和冻结走查由验收批次执行。
