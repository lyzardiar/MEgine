# Canvas 内联精灵与链接夹具

内联精灵按 `docs/designs/canvas-text-inline-sprites.md` §5，链接按 `docs/designs/canvas-text-links.md` §4。
`truth.json` 是离屏回放与断言的共同输入。IS 使用 320×180、640×360，探针物理坐标相同。LK 使用 1280×720、960×540，后一档指针坐标乘 0.75，保留小数；像素采样使用缩放后的整数下取整坐标。矩形和基线保留逻辑坐标。每个用例重置会话，同场景或同 `resource_chain` 的步骤连续执行。`reset_scene: true` 要求执行该步骤前重载同一场景并清零事件和按钮计数。IS-03 的透明孔、行外点和按压后裁出各用独立会话。`refresh` 在下一动作前更新布局及资源。

## 准备与变异

Python 使用 Pillow。准备 LK 副本还使用 fontTools，其中文字形继承 FA 的 `中` 矩形并补足测试文案字符，空格推进改为 10 px。活跃场景 `LinkMatrix` 写 v34，LK-09 从原始 v33 字节的 `LinkMatrixLegacy33` 加载字面量对照。IS 直接复制 FA 拉丁和 CJK 字体、侧车与 FontSettings，空格为 5 px。`meproject.ron` 与场景在复制字体后可供 CLI、Editor 和 Player 共用。

```powershell
$out = 'tmp/docs-artifacts/canvas-text-inline-sprites'
python -B scripts/verify-canvas-inline-sprites.py check-inputs
python -B scripts/verify-canvas-inline-sprites.py prepare "$out/is-mixed"
python -B scripts/verify-canvas-inline-sprites.py prepare "$out/is-link"
python -B scripts/verify-canvas-inline-sprites.py prepare "$out/lk" --profile LK
```

`Geometry.png` 的切片 1 是 16×12 青色几何图，内部 8×6 透明孔，按点采样。切片 2 是洋红邻片，保留它以便移除切片 1 后导入器仍有合法切片。图集只收录切片 1。

每条资源链使用独立 IS 副本。初始 Cook 后从候选的图集清单取当前页相对路径。`repack` 改图集 padding，随后重 Bake 并确认运行端切换到新页。`atlas-page` 隔离该页，用原会话确认源回退。`source-slice`、`restore` 与 `wrong-guid` 依次触发占位、恢复与错误 GUID 拒绝。页隔离后保持候选的自动重 Bake 关闭，直到取到该状态的证据。

```powershell
$project = "$out/is-mixed"
python -B scripts/verify-canvas-inline-sprites.py mutate $project repack
# 候选重 Bake，按新清单设置 $page。例如 Library/Cache/sprite-atlas/generations/<generation>/page-00.mcook
python -B scripts/verify-canvas-inline-sprites.py mutate $project atlas-page --page $page
python -B scripts/verify-canvas-inline-sprites.py mutate $project source-slice
python -B scripts/verify-canvas-inline-sprites.py mutate $project restore --page $page
python -B scripts/verify-canvas-inline-sprites.py mutate $project wrong-guid
```

## 候选报告对账

真实 Editor Game 可从仓库根目录用已固定的候选二进制采集两档 IS-01～06。入口在每组回放中新建隔离工程，通过真实 Play、Game 合成器、指针路由与 Canvas 无障碍快照采集。IS-05 的混排链和链接链各自在同一个 Play 会话中经历换页、缺页回退、缺片、恢复及错误 GUID 占位。输出目录须为新采集目录。

```powershell
python -B scripts/verify-canvas-inline-sprites.py capture-editor --binary $editor --candidate $commit --output "$out/editor-is"
```

输出包含 `editor-game-raw.json`、带二进制与证据 SHA-256 的 `editor.json`，以及 `editor-game/<分辨率>/<用例>/<步骤>/` 下的 PNG 和资源见证。断言失败时进程返回非零，已采样的步骤、错误和证据保存在回执中。需要直接复现采集和断言时，在仓库根目录运行 `& $editor --verify-inline-sprite-game "$out/editor-is-raw" --nographics`。

Player 从普通工程采集两档 IS-01～06，驱动默认准备隔离夹具，也可用 `--project` 指定已准备的 IS 副本。包模式使用同一冻结候选发布的 BIN 工程及随包 Player，采集 IS-01～04 和 IS-06 载荷，再用候选 CLI 在另一个副本中检查严格坏切片 Cook。两个模式各自创建会话副本，包模式复用已发布的图集页及字体。

```powershell
crew-build -- python -B scripts/verify-canvas-inline-sprites.py capture-player --binary $player --candidate $commit --output "$out/player-is"
crew-build -- python -B scripts/verify-canvas-inline-sprites.py capture-player --binary "$package/me-player.exe" --package $package --cli $cli --candidate $commit --output "$out/standalone-is"
```

报告分别为 `$out/player-is/player.json` 和 `$out/standalone-is/standalone.json`。原始 Player 命令、进程退出码、每次采样的场景归档、会话和文件指纹在回执中。直接复现原生采集的入口是 `me-player --nographics --verify-inline-sprite-player TRUTH.json INPUT_DIR OUTPUT_DIR`。包内回放追加 `--inline-sprite-package`，严格 Cook 回执由驱动补入。

固定字体 Editor Game 定向探针采集 LK-01 与 LK-05 两档。报告 `editor-link-game.json` 保存字体指纹、实际链接分片、事件和 RGBA。LK-05 保留逻辑裁剪线 `y=100`，子文本移至 `y=48`，使 `clip_half` 在裁剪线上方有可见固定字形。探针检查线下像素和三个点击点，并将跨行常态、悬停、按压色逐通道与真值对账。缺少固定字体或任一断言失败时返回非零。

```powershell
python -B scripts/verify-canvas-inline-sprites.py prepare "$out/lk-link-game" --profile LK
& $editor --nographics --verify-canvas-link-game "$out/lk-link-game" 'tmp/docs-artifacts/canvas-text-links/lk-game'
```

由候选回放器读取 `truth.json` 的 `scene`、`steps` 与 `actions`，从实际布局、离屏 PNG、事件 trace、语义快照及 Cook 清单生成报告。`click` 是左键按下和释放，其前置移动由回放器处理。`events` 是该检查点新增的有序事件，`count` 为同会话的点击计数。`button_clicks` 读取祖先按钮的事件计数。`hit_rects` 按段序号和行号排序。`Missing`、`Atlas` 和取消原因按真值字段从候选诊断归一。

`InlineLink` 的文字通过 `UiTextLinks` 分片接收指针。透明孔派发一次 `reward`，父按钮计数为 0。第二行分片外只有父按钮点击，计数为 1。按压后裁出记录一次 `ClippedOrMovedOut`，当前会话父按钮计数为 0。Editor 回执用 `session` 和 `button_clicks_before` 见证每次输入前的重置，`button_clicks_cumulative` 汇总三个独立分支，依次为 0、1、1。

夹具沿用场景归档契约，内联精灵使用 `UiText` 的 `inline_sprites_enabled` 和 `inline_sprite_bindings`，链接使用 `ui_text_links`。

三份报告 `schema_version=1`，包含 `mode`（`editor`、`player` 或 `standalone`）、`candidate`、`binary_sha256`、`fixture_sha256`（`truth.json` 的 SHA-256）以及 `runs["320x180"]["IS-01"]["mixed"]` 等映射。每个检查点填 `expect` 里的实际字段。像素字段由文件取样，填相对于报告的 `frame` 和 `frame_sha256`。资源链填 `resource`，含 `epoch`、实际 `path`、`sha256`、`command` 与 `exit_code`。恢复与变异使用候选的资源代际，证据同时保留原始事件、清单和截图。

独立包从发布输出启动，运行时隔离源码树。包内正例跑 IS-01～04，IS-04 的失效观察使用正例包的隔离副本。IS-06 单独记录严格坏切片 Cook。Editor 与常规 Player 报告另覆盖 IS-05、IS-06 旧标记和 LK-01～10。

采集命令生成独立 IS 回执。全量对账使用同一候选汇总后的 IS 和 LK 回执。

```powershell
python -B scripts/verify-canvas-inline-sprites.py verify --profile IS --editor "$out/editor-is/editor.json" --player "$out/player-is/player.json" --standalone "$out/standalone-is/standalone.json"
python -B scripts/verify-canvas-inline-sprites.py verify --editor "$out/editor.json" --player "$out/player.json" --standalone "$out/standalone.json"
```
