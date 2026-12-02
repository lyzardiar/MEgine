# task_b524c8e1｜2D 相机堆叠候选离屏视觉走查

## 范围与证据

按[系统规格 §4～5](../designs/camera-stack-2d.md#4-inspector快照与归档)和 [UE §5](../designs/camera-stack-2d-ue.md#5-候选离屏走查布置)验收 CS-02～05、CS-07。固定候选 `3420f5df016fcf91f0f4f7bbb99a3198a557f421`，Windows x64 Release Editor SHA-256 `8855da0368ba13b198ea73f8017baa8bc1bc7c6618925a8f747032e8853b6b52`，AMD Radeon RX 6800 XT／Vulkan。通过同一候选的画面、事件、事务及保存重开记录取证。

- QA 交接与验收根为 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-3420f5d/`。输入事件、图像和实际命令见其 `final-02/acceptance.json`，Inspector 原始图及结构记录在 `final-02/authoring/inspector/`。
- 本轮复核目标文件为 `docs/test-records/task_b524c8e1.md`。本地证据索引、身份日志和两张检查裁图在 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_b524c8e1/`；原图尺寸、SHA-256、夹具指纹与报告关联均可由索引追溯。

## 逐项判定

| 用例 | 实际结果 | 证据 |
| --- | --- | --- |
| CS-02 重排、撤销与取消 | 1280×720 草稿图清楚显示插入线和拖动的 B 行，作者序列仍为 A／B，脏标及 Undo 保持初值，Game 中心为 `137,188,137`。释放后 B／A，掩码分别为 4／2，Undo 加一，Game 中心为 `188,137,137`。Undo／Redo 与键盘上／下移复现对应顺序和像素。Esc、迟到释放、同位拖放及边界键均未提交。 | `inspector-report.json` 的 `cs02-*`；`cs02-drag-draft-inspector.png`、`cs02-drag-release-inspector.png`、四类 Game 对照抓帧。 |
| CS-03 Resize 后层次 | `320×180 → 400×240` 后中心色仍为 `137,188,137`，新白标记 `(280,80)`、旧位置 `(220,60)` 为黑。首输入在新 Q `(120,120)` 只给 Global Button 一次 Click，Canvas 顺序仍为 Base／A／B／Global。同输入步 Resize 与点击也通过。目标归零取消一次，恢复后的迟到松手零 Click。 | `final-02/editor-resize-first-input/`、`editor-resize-and-click-same-input-frame/`、`editor-zero-cancel-late-release/` 及对应 Player 回放。 |
| CS-04 失效与竞争 | 断链的 RON／BIN 重开均保留 `Missing #102`、原掩码 2 及行序，树记录给出 `Skipped · Target deleted`。同源码独立测试中真实 Delete／Undo 在两档重绑 #102，恢复首帧最大差 0 LSB。Base 竞争共 8 组，#101／#105 各按场景顺序胜出，落选各报一次。禁用的 B Canvas 取消捕获一次，后续 A 仍可点击。断链截图的可视差额见下节。 | `cs07-narrow-missing-inspector.png` 及同名树记录；`cs04-undo/undo.json`；`cs01-04-09/acceptance.json`；`final-02/editor-inactive-held/host.log`。 |
| CS-05 层次与输入 | 重叠区域四点为白／青／黄／红，逐次各只命中 Global／B／A／Base。重排后 `(95,90)` 为黄且只点中 A。按住 B 后重排再松手，虽然释放命中 A，Click 仍为零；新按压才点中 A。一次 Backspace 仅将 A 输入框 `xy → x`，其余保持 `xy`。 | `final-02/editor-ab-overlap-pixels/`、`editor-overlap-and-reorder/`、`editor-reorder-held/`、`editor-backspace/` 及对应 Player 回放。 |
| CS-07 只读、Stop 与窄栏 | 880×640／200 px Inspector 上下移实际中心命中，矩形 `24×24`。Play 后续释放没写入草稿，Play／Pause 均报告只读，点击掩码不打开弹层。运行期排列切 A／B 且中心色为 `137,188,137`，Stop 回到 B／A、B 掩码 `0x80000004`、脏标及 Undo／Redo `1／1`，Game 中心 `188,137,137`；RON／BIN 重开匹配。 | `inspector-report.json` 的 `cs07-*`、`cs07-narrow-play-inspector.png`、`cs07-narrow-pause-inspector.png`、`cs07-narrow-stop-inspector.png` 及 Game 抓帧。 |

## 复跑方式与范围

原 QA 驱动和作者驱动均退出 `0`。本轮执行冻结 Editor `--engine-info`（退出 `0`）、证据 SHA-256 复算、状态与事件对账和 PNG 复读。45 个 Inspector 检查点、36 条中心命中记录、15 对双端 Game 终帧及 10 个选定 Game 像素探针复核通过，双端全帧最大差 `0 LSB`。候选、代码与输入复用已签收数据。

**CS-04 断链图取帧缺口。** 现有 880×640 原图在堆叠标题后裁切，画面中看不到断链行。保留原截图和树证据。标准复跑从仓库根执行下列命令，打开结果中的 `cs07-narrow-missing-inspector.png` 及其同名树记录即可复现取证差额。

```powershell
$handoff = Get-Content 'tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-3420f5d/handoff-task_b524c8e1.json' -Raw | ConvertFrom-Json
& $handoff.editor.path --nographics --verify-camera-stack-2d-inspector 'tmp/docs-artifacts/camera-stack-2d/task_b524c8e1/release-3420f5d' --no-gpu-timestamps
```

补图时从删除 A 或重开断链 RON 后选择 Base 的状态开始，将 Inspector 滚动到第二行再抓帧。验收画面应同屏显示 `Missing`、`#102` 和 `Target deleted`，另取替换弹层及可用候选状态。当前交接证据未单列这组图，也未展示落选 Base 的定位操作，不据后台竞争日志给这些界面动作判通过。本轮范围为离屏走查。
