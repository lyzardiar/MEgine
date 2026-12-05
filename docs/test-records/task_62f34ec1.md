# task_62f34ec1 Canvas 固定行高虚拟列表集成交接

## 候选范围

- 当前任务分支包含几何与行键 `1c0bdbb`、场景归档与 Prefab `147d712`、运行池与输入 `b52562b`、QuickJS `6cdbdaf`、作者工具 `54724a7`、回放入口及资产 `a48ec85`，以及场景与行模板夹具 `f9b407a`。`e1d82b0` 同步了当时的主干。
- `crates/me-ui/src/virtual_list_{math,identity}.rs` 提供闭式可见窗口、同帧钳制和稳定键对账。`crates/me-ui-bridge/src/canvas_virtual_list.rs` 和 `canvas_virtual_list/` 管理行实例复用与帧重建。`canvas_virtual_list_input.rs` 保留同窗重排的实体与代次，清理过期按压、焦点、IME 和浮层，并按最小滚动跟焦。集成时补充手柄十字键断言，运行池主文件为 479 行。
- `crates/me-scene/src/format/legacy/v57.rs` 冻结 `MSCENE57`，虚拟列表分片首次使用 `MSCENE58`，集成后写入 `MSCENE59`。`crates/me-scene/src/canvas_virtual_list.rs`、`virtual_list_template.rs`、`format/virtual_list.rs` 与 Prefab 模块覆盖模板双遍克隆、引用重映射、断链与瞬态隔离。`crates/me-script/src/virtual_list_api/` 和 `virtual_list_api.rs` 提供原生 QuickJS 行数据与生命周期接口。
- `crates/me-editor/src/inspector_virtual_list.rs`、`inspector_virtual_list_actions.rs`、`canvas_virtual_list_gizmos.rs` 接入四处创建入口、Inspector、事务、Scene 2D 预览和 Play/Stop。`crates/me-editor/src/headless_virtual_list.rs` 与 `crates/me-player/src/canvas_events.rs` 接入双端验证。`assets/canvas-virtual-list/` 包括固定场景、Prefab、JS 和两份事件 RON，五个侧车的版本、导入类型及 GUID 与 §4.1 一致。

## 本轮定向检查

| 命令 | 实际结果 |
| --- | --- |
| `git diff --check origin/rewrite/v2...HEAD` | 退出 0。 |
| `npm.cmd run check:asset-meta` | 退出 0。扫描器覆盖 119 个资产，错误、缺失和未跟踪计数均为 0。虚拟列表另按 §4.1 对照五个侧车和场景稳定 ID。 |
| 夹具静态核对 | 退出 0。5 个 GUID、14 个稳定实体 ID、两个尺寸各 34 个检查点与预期一致。按 §4.1 顺序串接五个侧车原始字节的 SHA-256 为 `933cbf5884dd71b01027d861493741a740f7bb61994b85b606b418a15e9782d5`。 |
| `node --check assets/canvas-virtual-list/scripts/VirtualListHarness.js`、`node --check crates/me-script/src/host_api.js` | 均退出 0。 |
| `python -B scripts/test-verify-canvas-virtual-list.py` | 退出 0，11 通过，0 失败。覆盖独立对账器，实机回放由批次验证。 |
| `python -B scripts/check-arch.py` | 退出 0，检查 26 个包，45 项文件行数软警告。`controls.rs` 净增 0 行。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <本轮三个 Rust 文件>` | 三个文件均退出 0，语法解析通过。 |
| `cargo check -p me-editor --message-format=short` | 提交时在受管队列排队，尚无退出码。 |
| `cargo test --locked -q -p me-ui-bridge --test canvas_virtual_list_runtime` | 提交时在受管队列排队，尚无退出码。日志见 `tmp/docs-artifacts/task_62f34ec1/bridge-runtime.log`。 |

分片实测供复用。`cargo test -q -p me-ui --test virtual_list` 8 通过，`cargo test -q -p me-scene --lib virtual_list` 6 通过，`cargo test -p me-script -q virtual_list_` 3 通过，`cargo test -p me-scene -q virtual_list_script_` 在分片隔离适配快照 2 通过，以上均退出 0。各结果绑定分片记录中的源码版本。

## 待批次验证

本单签收后由 `task_eb874c17` 冻结候选并从仓库根目录执行下列无头命令。实际门禁、像素探针和日志存入 `tmp/docs-artifacts/task_62f34ec1/`。`$editor`、`$player` 为 QA 冻结的两个候选程序路径。

```powershell
$out = 'tmp/docs-artifacts/task_62f34ec1'
& $editor --nographics --verify-canvas-virtual-list "$out/editor" > "$out/editor.log"
& $player --project "$out/editor/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1280 --height 720 --canvas-event-script assets/canvas-virtual-list/repros/events-720p.ron --headless-capture "$out/player-720p.png" > "$out/player-720p.log"
& $player --project "$out/editor/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1024 --height 768 --canvas-event-script assets/canvas-virtual-list/repros/events-768p.ron --headless-capture "$out/player-768p.png" > "$out/player-768p.log"
```

验收读取 `editor/virtual-list-gates.json`，覆盖 VL-01～07 和 UE-VL-01～06。两端各尺寸检查 F00～F27 真值、F19 贴底和防穿透像素、三次 `RowIdentityStale` 零误触、F27 行回调。F28～F33 追加两种同键重排路径，旧坐标释放零点击，新位置释放一次并报告最新索引。`scripts/collect-canvas-virtual-list.py` 将候选日志转换为 `scripts/verify-canvas-virtual-list.py` 的逐帧输入。待核对项包括万行扫掠的运行池上界、旧 ScrollRect 回归、瞬态零写入、Stop 清理和 200 px 作者体验。

## 与 rewrite/v2 的合并验证

`81edccf` 合并处理 `crates/me-scene/src/format.rs`、`crates/me-scene/src/format/` 和 `crates/me-scene/src/transaction.rs` 中的 55 个冲突文件。合并归档写入 `MSCENE59`，读取兼容虚拟列表和渲染纹理两种 `MSCENE58` 布局及 `MSCENE57`。

- Rust 语法解析覆盖 55 个冲突文件及两处归档配套文件。命令为 `rustfmt --edition 2024 --emit stdout --config skip_children=true <文件列表>`，退出码 0。
- `cargo check -p me-scene --message-format=short` 和 `git diff --cached --check` 均退出 0。
- `cargo test -q -p me-scene --lib mscene58_preserves_both_parent_layouts` 退出 1，测试用例未执行。测试构建报告 `me_script::virtual_list_api`、`ScriptHostAdapter` 虚拟列表方法及 `ImageColor` 缺失（E0432、E0433、E0407、E0531），当前树的 `crates/me-script/src/` 包含对应定义。待核查测试构建所用依赖产物，再运行该定向命令确认迁移。结果来自受管命令输出，无新增本地产物。

## 复审定向验证

共享 Debug 缓存中的 `me-script` 依赖清单不一致，`me_script-9e2e3b851125ee14.d` 含 `virtual_list_api.rs`，另有清单缺少该文件。旧失败命令未记录链接的具体产物路径。复跑用 `--config profile.test.package.me-script.opt-level=1` 为该依赖选用独立的测试产物，仍使用主工作区共享 `target/`，测试构建成功解析现有接口。

`832102d` 合入 `rewrite/v2` 的 `090f747`，补齐 `canvas_virtual_list/frame.rs` 的类型导入并修正 `canvas_nodes.rs` 的闭包借用。`52e5faa` 调整 `canvas_virtual_list_runtime.rs` 中的重排坐标与输入控件夹具。该提交只改运行态测试文件，归档验证输入与 `832102d` 一致。

`9b50280` 修复 `crates/me-scene/src/virtual_list_template.rs` 的首次模板捕获。Bevy 在瞬态组件尚未注册时无法创建原查询，导致首次捕获漏掉子节点并保留指向原模板的导航引用。现按 `ParentEntity` 查询并逐个排除瞬态实体。运行态用例校验克隆控件的身份、父子关系、Canvas 帧节点和回收后的输入值。

| 实测提交 | 命令 | 实际结果 | 日志 |
| --- | --- | --- | --- |
| `832102d` | `cargo test --locked -q -p me-scene --lib --config profile.test.package.me-script.opt-level=1 mscene58_preserves_both_parent_layouts` | 1 通过，0 失败，退出 0。虚拟列表与渲染纹理两种 `MSCENE58` 均保留字段，合并后的 `MSCENE59` 往返相等。 | `final-mscene58.log` |
| `832102d` | `cargo test --locked -q -p me-ui-bridge --test canvas_virtual_list_runtime --config profile.test.package.me-script.opt-level=1` | 5 通过，2 失败，退出 101。失败涉及同键重排越过拖拽阈值和行内输入夹具。 | `final-runtime.log` |
| `52e5faa` | 同上 | 6 通过，1 失败，退出 101。同键重排通过，随后用本地诊断断言确认行内导航仍指向作者模板。 | `runtime-recheck.log`、`runtime-diagnostic.log` |
| `9b50280` | 同上 | 7 通过，0 失败，退出 0。行内导航、文本回收恢复和 IME 清理均通过。 | `runtime-final.log` |
| `9b50280` | `cargo test --locked -q -p me-scene --lib --config profile.test.package.me-script.opt-level=1 mscene58_preserves_both_parent_layouts` | 1 通过，0 失败，退出 0。两种 `MSCENE58` 字段保留及 `MSCENE59` 往返均通过。 | `mscene58-final.log` |

复审日志归档在主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_62f34ec1/merge-recheck/`。`runtime-final.log` 的 SHA-256 为 `c3595587cf57b45945667ddec52ea36ad8e982bdfd5726819d15c0ef2f333eda`，`mscene58-final.log` 的 SHA-256 为 `fc33d8d615f9f36fda173bc6ebad4b66e6e63b1cc34daedc4c4e0bcf474cd71b`。

复核时远端 `rewrite/v2` 为 `090f747`，仍写 `MSCENE58`。`git merge-tree --write-tree origin/rewrite/v2 HEAD` 退出 0，本候选继续写入 `MSCENE59`。交付记录提交仅更新本文，测试输入对应 `9b50280`。
