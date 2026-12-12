# Animator 覆盖层作者入口与预览走查

任务 `task_c6aa7e3c`。冻结候选 `d7b2d4758fc3a67354c20ec9c2b52da3983cac39`，Windows x64 MSVC Release，默认特性。夹具准备和离屏回放均退出 0。409／381／200 px 窗口分别以 228／200／200 px 侧栏检查 36／35／35 帧，四个回放阶段均通过。U01 另有一项视觉不符合，见下表。其余用例按实际证据范围签收。

| 用例 | 实测判定 | 证据（相对 `frames/<窗口宽度>/`） |
| --- | --- | --- |
| AOL-U01 窄栏 | 部分通过。200×180 px 视口的 Graph 返回、层行方向键与 Space、相邻控件 Tab／Shift+Tab、错误滚入与焦点描边通过。回放断言覆盖其检查节点的横向边界，容差 0.02 px。200 px 错误帧的基础层名称仅剩省略号，覆盖层仅显示 `Ov...`，两个层行均无全文提示入口。完整正反 Tab 链和长状态名的实际提示浮层未逐步回放，长状态名已核对节点全文。 | `layer-switched.png`、`weight-rejected.png`、`long-state-name.png` |
| AOL-U02 基础层保护与创建 | 已覆盖项通过。旧档基础层固定 1，层详情无移除入口，初始 Undo／Redo 为 0／0。创建空覆盖层权重 0，Undo 深度到 1，首状态成为默认后到 2。回放以同名状态核对选择、视图、共享参数、端点隔离及切层清除挂起连线，切层本身零事务。基础层按 Delete 和菜单的组合未单独回放。 | `base-protected.png`、`override-created.png`、`same-name-{base,override}.png` |
| AOL-U03 权重边界 | 已覆盖项通过。依次提交 0.25、0.4999、0.5、1、-0，Undo 深度 3 至 7，-0 存为正零。-1、2 与 NaN、Inf、abc 分别报告越界和非有限数错误，保留输入焦点与已提交值，Save 被拦截，文件和栈不变。Esc 与失焦清理草稿。228 px 侧栏完成滑条拖动、松开单事务及 Undo／Redo。200 px 侧栏未单独拖动。离散阈值由 U06 的 Sprite 帧断言覆盖。 | `weight-{0.4999,0.5,rejected}.png`、`409/weight-dragged.png` |
| AOL-U04 移除、撤销与重做 | 已覆盖项通过。确认区显示 3 状态、2 转移、权重 0.25，初始焦点 Cancel，Esc 后返回 Remove 且栈为 0／0。确认后焦点到基础层，栈为 1／0。Undo 恢复整层数据与覆盖层焦点，栈为 0／1。Redo 再次移除，栈为 1／0。移除前后相机和滚动值未逐字段对账。 | `remove-{confirmation,undone,redone}.png`、`removed.png` |
| AOL-U05 保存重开 | 已覆盖项通过。三档 Save 中心命中，保存清除 Controller 脏标并保留 Scene 状态、控制器历史和 GUID sidecar。重开回基础根图，两层、默认入口、权重、状态、顺序边、共享参数及引用匹配。移除保存后省略扩展键。旧档保存重开保留入口、边、引用和 GUID。独立复核同候选 QA 的 AOL-07 旧档轨迹，F30 基础状态 Alert，边 Idle→Alert，Sprite slice 19。F30 轨迹来自 QA 夹具，回放未重新执行刚保存的旧档副本。 | `saved.png`、`reopened.png`、`removed-reopened.png`、`legacy-reopened.png`，QA 的 `runtime/editor/{legacy,legacy-with-override}.json` |
| AOL-U06 编辑预览 | 已覆盖项通过。Restart F0 权重 0／0.25／0.4999／0.5／1，锚点 X 为 10／15／19.998／20／30，Sprite slice 为 1／1／1／3／3。暂停试值并切层仍显示已采样权重 1、F0，Step 后显示 0.25、F1，BasePose 与 OverridePose 均为 tick 1。事件夹具零派发，退出后沙盒姿态清除，作者值 0.5、两类脏标和 Controller 历史保持原值。 | `preview-weight-*.png`、`preview-{pending,stepped,events-suppressed}.png` |
| AOL-U07 Play 读数 | 已覆盖项通过。F0 为 A／U、tick 0、权重 0.5。F5 为 B／V、tick 4、权重 0，显示静音且仅基础层发事件。F6 为 B／V、tick 5、权重 0.5，事件为 B1／V1，无覆盖事件补发。暂停写入 1 后两次刷新仍为 0.5 · F6，单步发布 1 · F7。暂停写入由回放直接调用运行时接口，F5／F6 使用夹具脚本。Stop 保留作者权重 0.5，重播从 0.5 · F0 开始。 | `play-f{0,5,6}.png`、`play-{paused-step,stopped,restarted}.png` |

## 整改项

- AOL-U01，交 Editor Animator 程序修复。200 px 侧栏选中覆盖层后提交 `abc`，`frames/200/weight-rejected.png` 中两条层名因同排权重和锁图标被截断。权重、错误和输入框焦点可读。调整 `crates/me-editor/src/animator_override_layers.rs` 中的 `layer_row`，给层名保留可读空间。若仍有省略，给 `crates/me-editor/src/inspector_anim2d_blend/ui.rs` 的 `tooltip` 增加 `AnimLayerBase`／`AnimLayerOverride` 的悬停与聚焦全文入口。复验时检测层行实际文本和全文提示，保留现有几何断言。当前回放的几何边界断言无法发现文字在控件内部被裁切。

## 复现与证据

从托管工作树运行 PowerShell。两个命令实际均退出 0。

```powershell
$run = 'tmp/docs-artifacts/task_c6aa7e3c/d7b2d47'
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/d7b2d47'
python scripts/verify-animator-override-layer.py --prepare "$run/project"
& "$candidate/me-editor.exe" --nographics --verify-animator-override-layer-authoring "$run/frames" --project "$run/project"
```

- 候选清单 SHA-256 `c067bde3297822d26e6ca2f32818cd34e53ad074b441e7741547e74fb4c77ddf`，Editor SHA-256 `bc68b728d7421c9b7ef38a56a49218211f3380d23d83b357d162a0f367b82df7`。两项与 QA 记录一致。
- 本次退出码、日志、106 张离屏帧及逐帧状态保存在共享仓库 `G:/work/github/MEgine/tmp/docs-artifacts/task_c6aa7e3c/d7b2d47/`。每档 `verdict.json` 包含层、焦点、历史、脏标、Save 命中及运行态读数。视觉抽检使用 `frames/200/weight-rejected.png` 和 `frames/200/remove-confirmation.png`，均为 200×180 px。
- 200／381／409 px 的 `verdict.json` SHA-256 依次为 `dd19a32254af159b9db7e88796193a6cd4b6a83c0a1747699743c9b3fba416b6`、`0862f1d804a1de640f787d1a34b0a2b8a0b376bfd1e66fc915a8ae13590f4ab5`、`b3018bbcd1bd944a4d80aa24a938d858df1aee4f4bdd92bce98eb3a040e1b419`。返工时从原始文件重算，补齐后两项各漏记的一位。
- QA 旧档轨迹位于共享 `tmp/docs-artifacts/task_f1ad6e6e/d7b2d47/runtime/`。参照 `docs/designs/animator-override-layer-ue.md`、`docs/test-records/task_f1ad6e6e.md` 和 `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar/override_layer.rs` 核对覆盖范围。待复验范围为 U01 整改与表中未覆盖操作。

## 返工复验

- 保留 `7cdcd0450fe2cda3190ef7d5fb7892804b097a10` 的通过项及原始产物。`74138ff` 已包含修复 `284a90f393b9332613b61fc4f723a388f0ba5bb3`。原始冻结候选 `d7b2d47` 早于该修复。
- 复核 `task_a58684fd` 的 Debug 回执及逐档 `verdict.json`。视觉抽检 `frames/409/weight-rejected.png`（228 px 侧栏）和 `frames/200/weight-rejected.png`（200 px 侧栏），两条层名、错误和输入焦点均可读。回执另记录两档各四次强制截断后的悬停／焦点全文提示通过。证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_a58684fd/`。
- 补验入口仍为 `--verify-animator-override-layer-authoring`。在 `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar/override_layer.rs` 增加层页签往返 Tab、基础层右键与图菜单检查，并对实际 200 px 侧栏拖动权重，检查松开前的事务数、松开提交及 Undo／Redo。

### 冻结 Release 复验

- QA 候选 `7cc96732a2a47477e6d4530cc3984bfdb8f4550b`，Windows x64 MSVC Release，默认特性。`git merge-base --is-ancestor 284a90f 7cc9673` 退出 `0`。候选清单 SHA-256 `6b2a8c62877b9013e6c378435a194063a19eac633b3bba257fdb670f1efb06ea`。Editor SHA-256 `da8a5b1ffcddbf9b3831aa5e08aaf59f956670d817ca6fd3c71ae4d8d84d7f44`，与清单一致。

```powershell
$root = 'G:/work/github/MEgine/tmp'
$out = "$root/docs-artifacts/task_c6aa7e3c/7cc9673-release"
python scripts/verify-animator-override-layer.py --prepare "$out/project"
& "$root/shared-release-candidates/7cc9673/me-editor.exe" --nographics --verify-animator-override-layer-authoring "$out/frames" --project "$out/project"
```

夹具准备和回放均退出 `0`。409／381／200 px 窗口对应 228／200／200 px 侧栏，共 118 帧，三档的作者、编辑预览、Play、保存重开四阶段均通过。三档 `verdict.json` 及视觉抽检的两张 `weight-rejected.png` 与 `task_a58684fd` 的原始文件逐项 SHA-256 一致。AOL-U01 错误态两条层名完整，错误焦点留在 `Field_AnimLayerWeight`，层控件横向溢出为 `0 px`。三档各通过四次强制截断后的悬停和焦点全文提示。方向键、Space 切层、相邻 Tab／Shift+Tab 与基础层 Delete 通过。

相对 `$out` 的关键帧为 `frames/{409,381,200}/weight-rejected.png`、`frames/{409,381,200}/AnimLayer{Base,Override}-{hover,focus}.png`、`frames/{409,381,200}/layer-switched.png`、`frames/{409,381,200}/base-protected.png` 和 `frames/409/weight-dragged.png`。该冻结候选的回放覆盖 228 px 滑条。完整 Tab 链、基础层菜单及 200 px 滑条补验入口由 `76ee087` 提供。

### 集成 Debug 补验

源码提交 `76ee08788e281e730f74fd54265a93c57f9a4ebb`。Editor SHA-256 `285bfa10a64eabd451bd70da7ab6a4b316cafd7bb273a074ded2d0e173c25b29`，回放前后核对一致。复用主工作区共享 `target`，执行单包构建和无头回放。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_c6aa7e3c/74138ff-debug'
cargo build --locked -p me-editor --bin me-editor --message-format=short
python scripts/verify-animator-override-layer.py --prepare "$out/project"
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-animator-override-layer-authoring "$out/frames" --project "$out/project"
```

构建、夹具准备、回放和 `git diff --cached --check` 均退出 `0`。409／381／200 px 窗口分别通过 70／70／72 帧。逐例补验结果如下，路径相对 `$out/frames/`。

| 用例 | 实测结果 | 关键帧 |
| --- | --- | --- |
| AOL-U01 正反 Tab、层切换 | 409／381 窗口各通过 14 个正向及 14 个反向焦点。200 窗口含 `Graph` 返回，各通过 15 个。所有焦点控件均在可见范围内。方向键移动层焦点，Enter 切回基础层，Space 切到覆盖层，历史深度保持 7／0。 | `{409,381,200}/tab-{forward,reverse}-*.png`、`{409,381,200}/layer-keyboard-{base,override}.png` |
| AOL-U02 Delete 与菜单 | 三档基础层 Delete 后仍显示固定权重 `1`，撤销／重做为 0／0。右键基础层行无菜单，基础图菜单无层操作，基础状态与边保持原样。 | `{409,381,200}/base-protected.png` |
| AOL-U03 200 px 滑条 | 381 和 200 窗口均命中 200 px 侧栏内滑条。拖动采样点产生零事务，松开提交 `0.75`，撤销深度从 7 到 8。Undo 恢复 `0`，Redo 恢复 `0.75`。228 px 同项通过。 | `{381,200}/weight-dragged.png` |
| AOL-U04～07 既有流程 | 各档作者、保存重开、编辑预览和 Play 四阶段全部通过，保留 `7cdcd04` 原结论及覆盖范围说明。 | `{409,381,200}/{remove-undone,saved,reopened,preview-stepped,play-restarted}.png` |

原始日志、逐档 `verdict.json` 及 `receipt.json` 保存在 `$out`。补验回执 SHA-256 `504a04ea07710da955614d47d4c0921dbfe7e33875217f44ba789cc6e204d3b2`。Release 批次若要求同一冻结二进制覆盖新增三项断言，候选需纳入 `76ee087` 的回放变更。配置为 Windows x64 MSVC Release 默认特性，目标为 `me-editor`，复用上面的离屏命令。
