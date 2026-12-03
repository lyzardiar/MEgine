# Canvas Image｜200 px Inspector 与裁剪视觉走查

任务 `task_afa97b4f`。按 [Canvas Image 按源纹理 Alpha 命中 §1、§2、§4](../designs/canvas-image-alpha-hit.md) 验收，**通过**。签收范围为 Windows x64 Release 候选 `57029e43e0c4cd0fd14abc9501f22777f5234936` 的 Editor Inspector 和 Game。版本变更仅为本走查记录。

## AH-07｜200 px Inspector

复核 QA 交接的七张 880×640 离屏原帧，Inspector 布局均为 `[680,69,200,547]`。保留 1:1 像素裁切为两张对照图，并以作者探针报告核对键盘、锁定和恢复行为。

| 状态 | 判定 | 原帧（均在 QA 证据根的 `authoring/`） |
| --- | --- | --- |
| 模式和阈值 | `Raycast Target` 下方可完整读出 `Hit Shape` 和当前选项。矩形态收起阈值。键盘选中 `Sprite Alpha` 后，`Alpha Threshold` 的标签与输入分行，`0.05` 完整可见。作者探针检查了展开后的两个可操作选项。 | `AH-07-rectangle.png`、`AH-07-keyboard_enable.png` |
| 键盘焦点和校验 | 模式选择器和正在编辑的输入均有清楚的粉色描边。非法草稿 `NaN` 和范围提示 `Enter a finite number from 0 to 1.` 完整可读。探针确认 Tab／Shift+Tab 在阈值与模式选择器间移动，Enter 进入编辑并显示焦点，合法值提交，非法值与 Esc 保留已提交值。 | `AH-07-keyboard_enable.png`、`AH-07-invalid_threshold.png` |
| 两个锁定态 | 两态均可读出保留的 `Sprite Alpha` 与阈值 `0`。就地说明分别为 `Raycast Target is off.` 和 `Filled uses Rectangle hit testing.`。探针确认两态锁定并保留字段。 | `AH-07-raycast_locked.png`、`AH-07-filled_locked.png` |
| 缺图及恢复 | 橙色提示 `Sprite alpha unavailable. Image pointer hits pass through.` 在栏内完整换成两行。资产恢复后提示消失，阈值编辑控件重新可用。 | `AH-07-source_missing.png`、`AH-07-sprite_recovery.png` |

## AH-05｜同一夹具的裁剪对照

用 QA 的 `fixture.zip` 另解出一份工程。仅将 `Geometry.mscene.ron` 中实体 22、25、28 的 `alpha_hit_threshold` 从 `Some(128/255)` 对应的归档值改为 `None`。使用同一冻结 Editor、同一视口、同一按下／释放坐标。清单只保留四个有原帧的 AH-05 变体，事件原样复用，真值按 Rectangle 调整。对齐每组第 2 步 Release 的 Game 裁切坐标，再逐像素比较解码后的 RGBA，四对 PNG 文件的 SHA-256 也分别相同。

| 变体 | 原帧与补抓帧的同名文件 | 尺寸 | 差异像素 |
| --- | --- | --- | ---: |
| Overlay 基准 | `AH-05-ReferenceOverlay-step-02.png` | 62×62 | 0 |
| Overlay 0.75 倍客户端 | `AH-05-RelativeOverlay-step-02.png` | 50×51 | 0 |
| 祖先 RectMask2D | `AH-05-AncestorRect-step-02.png` | 62×62 | 0 |
| 祖先 UiMask | `AH-05-AncestorTemplate-step-02.png` | 62×62 | 0 |

共比较 14,082 像素。基准和缩放 Overlay 的两个透明点在 Sprite Alpha 下命中 `Under`，在 Rectangle 下命中 `Top`。祖先矩形裁剪和图像遮罩排除的 X=5 在两模式下均命中 `Under`。共享 AH-05 回放也确认宿主 Alpha 阈值过滤自身图像后，满足既有遮罩的独立子按钮仍能命中。

## 执行与证据

- QA 证据根为 `G:/work/github/MEgine/tmp/docs-artifacts/canvas-image-alpha-hit/task_3291335a/retest-57029e4/`。原帧在 `editor/`、`authoring/`，作者探针在 `authoring/editor-authoring-report.json`（退出 0，六组检查），Game 在 `editor/editor-alpha-hit.json`（退出 0，AH-05 为 13 个变体、64 步）。`handoff-task_afa97b4f.json` 的 SHA-256 为 `94731bdf14eb173ce1c1a90d962641d757ac25ec47ecd0828642de89df149978`。
- 冻结清单为 `G:/work/github/MEgine/tmp/shared-release-candidates/57029e4/candidate.json`，同目录 `me-editor.exe` 的 SHA-256 为 `0e4a825cd202e3c6fd8cf265408b7ec87297a948e18310962ad3f4fd4e58931e`。用 `python -B -`、`hashlib.sha256` 和 Pillow 校验交接中 15 个文件的指纹及 11 张原帧的尺寸，退出 0。以两张 1:1 拼图抽检七个 Inspector 状态，展开选项和键盘顺序取自作者探针。
- 本任务证据根为当前任务工作树下的 `tmp/docs-artifacts/canvas-image-alpha-hit/task_afa97b4f/`。从工作树执行下列离屏命令，`$out` 指向该相对目录，`$candidate` 指向上述冻结 Editor，`rectangle-project` 为上节的对照工程。最终退出 0，四个变体共 24 步、零失败。首次对照的四个检查因将 Alpha 专用裁剪诊断标签写入 Rectangle 真值而退出 1，将对照标签修正为 `rectangle` 后复跑，两个裁剪变体的赢家仍为 `Under`。

  ```powershell
  & $candidate --nographics --project "$out/rectangle-project" --verify-canvas-image-alpha-hit "$out/rectangle" --canvas-image-alpha-hit-case AH-05 --canvas-image-alpha-hit-capture
  ```

- 以 `python -B -` 和 Pillow 的 `convert('RGBA')`／`getdata()` 比较 QA 的 `editor/` 和本任务的 `rectangle/` 同名帧，退出 0。`pixel-comparison.json` 记录所有帧路径、裁切坐标、差异像素数和命中结果，SHA-256 为 `6c74de2f34183739f1064222e03dfc815ff86ac8f6218f7fd769b0b8ac1d31ba`。补抓回执在 `rectangle/editor-alpha-hit.json`，SHA-256 为 `56187c03f0604d61203fcd9f3f6b74271638cf56302918eafa7aefd3116e4c3c`。Inspector 拼图为 `inspector-controls.png` 和 `inspector-conditions.png`。
- 本任务无待测项。风险边界为候选的 200 px 作者探针及指定 Game 裁切区，作者回放复用 QA 原帧，Player 输入与 Cook 结论见 [QA 记录](task_3291335a.md)。
