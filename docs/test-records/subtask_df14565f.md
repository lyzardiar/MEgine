# subtask_df14565f 虚拟列表双端无头验收

## 变更

- Editor `headless_virtual_list.rs` 与 `headless_virtual_list/authoring.rs` 提供 `VL-01～07` 和 `UE-VL-01～06` 门禁。输出 `virtual-list-gates.json` 和 RON/BIN 往返文件。旧 ScrollRect 两项检查在同一进程调用既有入口。
- Player `canvas_events.rs`、`canvas.rs`、`headless_capture.rs` 接入 `VirtualListCheck`，只对带该检查的回放帧使用步进后观察。双端使用 `me-ui-bridge/src/canvas_virtual_list_replay.rs` 的运行态观测，按作者名称查找时排除 `TransientSceneEntity`。
- `assets/canvas-virtual-list/scripts/VirtualListHarness.js`、`repros/events-720p.ron`、`repros/events-768p.ron` 与三个配对侧车。F00～F27 对应 §4.3。F28～F33 校验按住期间同键重排，同一行实体和 generation 得以保留，原坐标释放新增零点击，新坐标释放新增一次点击并上报新索引 2。F19 实际读回绿、黑、青三点和 Guard 命中，F27 校验脚本回调键和索引。
- `me-script` 与 `me-scene/src/script_host.rs` 增加 `setImageColor`，让行绑定更新实际 `UiImage` 底板。脚本按场景的 `controlsOnly` 配置分派控制按钮、键盘注入和行回调。
- `scripts/collect-canvas-virtual-list.py` 将一次候选的原始输出转换为独立对账使用的报告和探针。采集确认 34 帧均有观测和 PASS，再输出固定对账的 28 帧并绑定报告 SHA-256 与可执行文件 SHA-256。

## 实际检查

| 命令或操作 | 结果 |
| --- | --- |
| `npm.cmd run check:asset-meta` | 退出 0，检查 99 项，零错误。另将三个新增侧车的 schema、importer 和 GUID 与 §4.1 逐项对照，全匹配。 |
| `python scripts/check-arch.py` | 退出 0，检查 26 个 crate，45 条软告警。 |
| Node 模拟双脚本槽 | 退出 0。覆盖两个槽的实体字段和职责、三档数据、删除、跳转、反转、同键重排、三种底色及点击键与索引。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <改动的 Rust 文件>` | 退出 0，改动文件语法解析通过。 |
| Python 静态对账 | 退出 0。双尺寸各 34 帧，前 28 帧全部字段与独立真值 `316874d:scripts/canvas-virtual-list-truth.json` 一致，另核对两种重排释放断言。 |
| Python 合成日志采集 | 退出 0。确认报告指纹一致、导出 28 帧，并拒绝缺少 F33 PASS 的输出。 |
| `cargo check -p me-editor --message-format=short` | 退出 101。当前验收分支的基线缺少 `TransientSceneEntity`、`UiVirtualList`、`VirtualListRowInstance`、`VirtualListRuntimeData`、`RowIdentityStale` 和 `CanvasRuntime::virtual_list_state`。运行态接口参考上游 `b52562b`，场景组件和归档需随上游集成。 |
| `cargo check -p me-script --message-format=short` | 受管命令退出 1。共享 Debug 缓存缺少 `quote`、`syn` 的 rlib，`regex-syntax` 也无法写入依赖文件。编译停在依赖阶段，脚本包类型检查待在共享队列修复后复跑。 |

## 集成后复测

已对照 task_df4c06b5 的资产提交 `f9b407a`，场景、工程清单与 Prefab 待合入当前分支。F19 由脚本把行数据的 `color` 写至三节点模板的根底板，待候选离屏像素确认。UE-VL-05 在独立打开的验收场景中给行模板加两个本地探针控件，运行后检查 IME、文本保留、Dropdown 和跟焦。UE-VL-06 的辅助线污染由 F19 三个像素旁证，完整画面由候选 QA 走查。

合入上游并恢复共享构建缓存后，先重跑上表失败的单包命令，再用冻结候选执行。下例使用候选目录下的二进制，按两组尺寸执行 Player 参数。

```powershell
$out = 'tmp/docs-artifacts/subtask_df14565f'
& $editor --nographics --verify-canvas-virtual-list "$out/editor" > "$out-editor.log"
& $player --project "$out/editor/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1280 --height 720 --canvas-event-script assets/canvas-virtual-list/repros/events-720p.ron --headless-capture "$out/player-720p.png" > "$out/player-720p.log"
& $player --project "$out/editor/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1024 --height 768 --canvas-event-script assets/canvas-virtual-list/repros/events-768p.ron --headless-capture "$out/player-768p.png" > "$out/player-768p.log"
python scripts/collect-canvas-virtual-list.py --candidate $manifest --log "$out-editor.log" --out "$out/reconcile" --host editor --resolution 1280x720
```

对四组日志分别采集，交 task_5e28536c 的独立对账工具。门禁和双端回放未运行，候选和原始运行证据待 QA，计划保存到上面的 `tmp/docs-artifacts/` 路径。
