# task_ab97bf37 · RawImage 作者回放与 RT 指针隔离

按 [RawImage 规格 §2、§3、RI-06／07](../designs/canvas-raw-image-round3.md)验证。代码合流 HEAD 为 `54ae04cf7578cfff74935a147f361e18e0a61014`，包含作者回放 `1a7cff1` 和离屏探针 `5139186`。下方检查使用同一份共享 Debug Editor，SHA-256 为 `f0909e1614b86a14bd6d4b37ff349c8ba7c10db599b9026aa9dd1230b6dc62f1`，AMD Radeon RX 6800 XT，Vulkan。

## 变更

- `crates/me-editor/src/headless_canvas/raw_image.rs` 按 Inspector 的 `CanvasEdit_RawUv*` 节点定位和滚动，继续以 `RawUv*` 断言编辑焦点。逐笔检查作者事务，在任务副本内修改 Prefab 源并验证传播、单键还原和物化。Windows Debug 使用现有离屏回放的工作线程栈配置。
- `crates/me-editor/src/headless_render_texture/runtime.rs` 和 `runtime_pointer.rs` 在现有 RT 无头入口加入 RI-06。复用 `IsolationAndResize`，用现有 Game View 输入队列注入 Move、左键 Press 和 Release，记录生产路由中的命中、接收、捕获和点击。离屏目标须实时产出，并以采样像素证明两个输入点均落在离屏按钮内。
- 子单细项见 [作者回放](subtask_54b719e7.md)及[指针隔离](subtask_a37cfb59.md)。原失败回执通过 `git show 85110f4:docs/test-records/subtask_955272f2.md` 查阅。

## 复现命令

在任务工作树执行。`$fixture` 是原失败命令使用的源工程。Release 候选交接时将 `$editor` 指向新冻结的 Editor。

```powershell
$out = 'tmp/docs-artifacts/task_ab97bf37'
$fixture = 'G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/fixture/source'
& 'G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-editor.exe' --nographics --verify-canvas-raw-image-authoring $fixture 'assets/scenes/full.mscene.ron' "$out/baseline"
cargo build -p me-editor --locked --message-format=short
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-canvas-raw-image-authoring $fixture 'assets/scenes/full.mscene.ron' "$out/authoring"
& $editor --nographics --verify-camera-render-texture-runtime . RI-06-Pointer-Isolation 1280 720 "$out/rt-1280x720"
& $editor --nographics --verify-camera-render-texture-runtime . RI-06-Pointer-Isolation 1024 768 "$out/rt-1024x768"

New-Item -ItemType Directory -Force -Path "$out/negative-project/assets" | Out-Null
Copy-Item -LiteralPath assets/camera-render-texture -Destination "$out/negative-project/assets" -Recurse -Force
$negativeScene = Resolve-Path "$out/negative-project/assets/camera-render-texture/IsolationAndResize.mscene.ron"
$field = 'color: (0.0, 1.0, 1.0, 1.0), raycast_target: '
[IO.File]::WriteAllText($negativeScene, [IO.File]::ReadAllText($negativeScene).Replace($field + 'false', $field + 'true'))
& $editor --nographics --verify-camera-render-texture-runtime "$out/negative-project" RI-06-Pointer-Isolation 1280 720 "$out/rt-negative"
```

## 实测结果

| 检查 | 退出码 | 结果 |
| --- | ---: | --- |
| 原冻结候选 | 101 | 复现 `missing UiTree node RawUvX`。 |
| 单包 Debug 构建 | 0 | 共享 `target/`，有 5 条来自本次未修改文件的警告。 |
| RI-07 原入口 | 0 | 20 项回执。360 px 和 200 px 各 10 个控件可见且中心可命中。创建、绑定、清除、UV 和 Tint 的 Undo／Redo，零历史检查，双格式重开、Prefab 源传播／单键还原／物化和 Play／Stop 均通过。 |
| RI-06 1280×720、1024×768 | 各 0 | 每档 6 条事件，两点均覆盖离屏按钮。主按钮命中 3 次、点击 1 次，按下捕获、松开释放。离屏命中、接收、捕获、点击均为 0。 |
| RI-06 故障对照 | 1（预期） | 副本中的 `HudCyan` 在第二个点产生 3 条意外命中，报告记录全部失败事件。 |
| 改动审查 | 0 | `git diff --check dd83e6e..HEAD` 和 `git diff --cached --check`。 |

仓库本地产物根为 `tmp/docs-artifacts/task_ab97bf37/`。关键日志与报告已按 SHA-256 复核并复制到 `G:/work/github/MEgine/tmp/docs-artifacts/task_ab97bf37/`。

| 产物 | SHA-256 |
| --- | --- |
| `baseline/run.log` | `ed23f74743e6f1460351a6a16734d98d1144de44977d9cd45d340cfcabce4c48` |
| `authoring/authoring.json` | `fc9a47351797bc546e675659ddd2cc11eed6984dc5f1ca03264c92ec604eca6b` |
| `rt-1280x720/pointer-isolation.json` | `8b2077cbf17c038adf9c9fa2fbaa58f0821c085e7b3e8221d6590bb881b64e14` |
| `rt-1024x768/pointer-isolation.json` | `bba76373937960e1f4d7ede5ed07c57ccdc242b2650da011da0e7ebc41f8ffa3` |
| `rt-negative/pointer-isolation.json` | `66b684492e4cf80ca17813cdd3b3dc4840c741592e94545cd949e48da9425d6d` |

## 待批次验证

QA 在包含本任务的同一 Release 候选上复跑 RI-07 作者回放及两档 RI-06 输入探针，登记候选与报告指纹。RI-06 的旧 Image、历史档案和 RT 像素回归沿用 RawImage 候选批次。本次证据覆盖 Windows Debug Editor 的作者事务与输入路由。
