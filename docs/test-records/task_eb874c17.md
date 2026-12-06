# task_eb874c17 Canvas 虚拟列表 Release 验收

判定：**退修，本批验收失败。** 依据 `docs/designs/canvas-virtual-list.md` §4.2～4.4 和 `docs/designs/canvas-virtual-list-ue.md` §5.2～5.3。正式回放保留原始夹具。独立贴底探针在临时副本中缩短事件序列，单独判断像素和命中。

## 候选与输入

- 启动时远端集成分支 `rewrite/v2` 为 `318231b86e463bff7e221d55b5f61676c3c794ef`，tree `f07120129257c8a39a1cbe8975e856fd9a320c67`。已验证包含实现回执 `5c7abda`、夹具 `f9b407a`、逐帧工具 `00037ce`。验收输入为 `assets/canvas-virtual-list/`、`scripts/collect-canvas-virtual-list.py`、`scripts/verify-canvas-virtual-list.py` 和固定真值。本工作树相对候选的差异是三份子 QA 记录与 `9a2c34f` 的桥接测试探针。
- 以 `G:/work/github/MEgine` 为路径基准，`C=tmp/shared-release-candidates/318231b`，`E=tmp/docs-artifacts/task_eb874c17/318231b`。复用 `task_53550961` 构建的 Windows x64 MSVC Release，默认特性、locked/offline。原命令 `crew-build -- cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 退出 0。本单 Release 构建次数为 0。
- 核对工作树 `Cargo.toml` 和 `Cargo.lock` 指纹与清单相同，分别为 `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3` 与 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。主干在执行期间推进到 `75906d70798602fddd11dd977e4b9a9b01d44d44`，增量为本地化和音频；以下结果绑定启动时冻结候选。

| 候选文件 | 复算的 SHA-256 |
| --- | --- |
| `C/candidate.json` | `9d496632027bc3b465ec55625ebec2b07ed6262ce60a78662e75c761a21238f9` |
| `C/me-editor.exe` | `34471c69f8be8d16ba7d2309576e0b6899290aaf50eb1ef6e8d011422a8ec4eb` |
| `C/me-player.exe` | `62fd41a0a475167bc1c7cafcdf62b8b83eb79458477340eda3a3b49e86f85b68` |
| `C/me-cli.exe` | `c5e1293876eb23e858839922509520f555c12222234e52fe90ed85369cbf0748` |

## 虚拟列表逐项结果

| 门禁 | 实测 |
| --- | --- |
| VL-01 | 通过。Editor 校验工程及 5 个侧车，场景正常打开。资产完整性检查退出 0，119 项，缺失和错误 0。 |
| VL-02 | 未到达。组合门禁在作者用例之前栈溢出。Inspector 参数的独立单事务验收待复测。 |
| VL-03 | 失败。万行运行会话初始化断言失败，RON/BIN 零瞬态写入和二次侧车字节核验未执行。 |
| VL-04 | 失败。相同初始化断言失败，85,671 个预定采样点、每步 active≤8/free≤4/total≤12 与 599690 px 终点未获正式验证。 |
| VL-05 | 失败。Editor Game 与 Player 双尺寸四组均在 F06 首次不符。 |
| VL-06 | 失败。万行运行会话初始化断言失败，中途 Stop、零残留和 `scene_dirty=false` 未执行。 |
| VL-07 | 失败。正式组合进程栈溢出，退出 `-1073741571`（0xC00000FD）。独立 Mask/Scroll/Input 退出 101，8 通过、1 失败，C8/C9/C10/C11 预期清除输入焦点，实测 `focused_input().is_none()` 断言失败；包含裁切、命中、滚轮和拖动的其他组通过。独立 Content Fit 退出 0，11 通过、0 失败。 |
| UE-VL-01、02、03、04、06 | 各项正式门禁未到达。栈溢出发生在作者用例执行前，未生成正式 `virtual-list-gates.json`。 |
| UE-VL-05 | 正式门禁未到达。独立源级同槽跟焦探针由子 QA 复现失败，见跨包回执。 |

- F06 预期删除 `row_0001`，2 行、内容高 110、键 `row_0000,row_0002`、active/free/total 为 2/1/3、点击 1，取消 1 次且为 `RowIdentityStale`。四组实测均为 3 行、高 170、原三键、3/0/3、点击 1、取消 0。F00～F05 四组通过；正式序列 F07～F33 未到达，三次取消、F27 回调、F30/F33 两种同键重排释放均无正式双端实测。
- 将临时回放中的瞬时 `Key(DigitN)` 改为跨两帧的 KeyDown/KeyUp，F06 四组仍出现同一差异。输入副本及 Editor 日志在 `E/editor-key-edge/`，Player 日志在 `E/player-{720,768}/key-edge.log`。单纯延长按键保持无法让该夹具过关。
- 独立 F19 从空态经万行初始化直达底端，保留官方像素坐标和哨兵断言，去掉中间重排及历史点击/取消。Player 两尺寸均退出 0，`scroll_offset_y=599690`、active/free/total 为 6/0/6，命中 `Underlay_GuardBtn`。1280×720 在 (200,419)/(200,420)/(200,450) 分别为绿、黑、青；1024×768 在 (160,335)/(160,336)/(160,360) 实测同色，alpha 均 255。抓帧见 `E/player-{720,768}/isolated-f19.png`。Editor 在仅有虚拟列表夹具的副本中，用空输入补齐帧号，双尺寸均命中同一哨兵；像素读取前报 `offscreen target size mismatch`，套件随后栈溢出。该副本缺少旧回归夹具，VL-07 沿用正式独立入口的报告。
- Editor 与 Player 两档分别独立走查 F27～F33，缩短场景序列并重置历史累计值。F27 确认 `row_0002,index=0` 回调。两种按住释放路径在 F28/F31 固定行键通过后，都未得到 Digit4 所需的重排。F29 预期 0/1/2、实测 2/1/0；F32 预期 2/1/0、实测 0/1/2。第二条路径在升序时先输入一次 Digit4，再执行 F31/F32，以保留两次切换的脚本语义。F30、F33 的正式释放输入均未到达。Player 日志及事件在 `E/player-{720,768}/isolated-reorder-*.log` 和对应 `project/isolated-reorder-*.ron`，四次退出 1。Editor 临时输入、日志及退出码在 `E/editor-reorder-{old-slot,new-slot}/`，两次进程均以栈溢出退出。复现时在该目录的 `input` 下运行 Editor，参数沿用 `--nographics --verify-canvas-virtual-list <输出目录>`。
- 四次采集器退出均为 1，原因 `expected 34 ordered observations and PASS markers`。逐帧工具实跑退出 1，缺少正式报告输入；独立探针不作为正式 28 帧报告输入。合成自测 `python -B scripts/test-verify-canvas-virtual-list.py -q` 退出 0，11 项通过。
- 对四份原始观测的独立前缀对账 `python -B "$E/compare-partial-replay.py" "$E" scripts/canvas-virtual-list-truth.json "$C/candidate.json"` 退出 1。四组与固定真值均为 6/7，首差 F06；同尺寸 Editor/Player 的七帧观测完全一致。结果 `E/partial-replay-comparison.json` SHA-256 `76500afdb1fd7d271df001fd19d63b4b0afa62a85eb9422ecce2534a5c45c840`。

## 复现与交接

在仓库根执行。Player 暂存目录为 `E/player-<高度>/project`，其中 `assets/canvas-virtual-list` 为完整夹具副本，根部复制该夹具的 `meproject.ron`。保留每步的 `.exit` 与 `.log`。

```powershell
$C='G:/work/github/MEgine/tmp/shared-release-candidates/318231b'
$E='G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/318231b'
& "$C/me-editor.exe" --nographics --verify-canvas-virtual-list "$E/editor"
foreach ($h in @(720,768)) {
    $w=if ($h -eq 720) { 1280 } else { 1024 }
    $d="$E/player-$h"
    & "$C/me-player.exe" --project "$d/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width $w --height $h --canvas-event-script "assets/canvas-virtual-list/repros/events-${h}p.ron" --headless-capture "$d/final.png"
    & "$C/me-player.exe" --project "$d/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width $w --height $h --canvas-event-script "$d/project/isolated-f19.ron" --headless-capture "$d/isolated-f19.png"
    python -B scripts/collect-canvas-virtual-list.py --candidate "$C/candidate.json" --host player --resolution "${w}x$h" --log "$d/player.log" --out "$E/collected"
    python -B scripts/collect-canvas-virtual-list.py --candidate "$C/candidate.json" --host editor --resolution "${w}x$h" --log "$E/editor.log" --out "$E/collected"
}
& "$C/me-editor.exe" --nographics --verify-canvas-controls "$E/canvas-controls"
& "$C/me-editor.exe" --nographics --verify-canvas-content-fit "$E/canvas-content-fit"
Push-Location "$E/editor-isolated/input"
try { & "$C/me-editor.exe" --nographics --verify-canvas-virtual-list "$E/editor-isolated/out" } finally { Pop-Location }
```

- 独立对账的完整参数见 `docs/test-records/task_5e28536c.md`；使用 `E/comparator-candidate.json` 增补清单字段 `profile`、`build_exit`，值直接来自正式清单，原清单和二进制保持原样。四组路径均位于预期的 `E/collected`，采集失败证据保存在该目录之外。
- 主要原始日志 SHA-256：`editor.log` `e7f23c5e886eb90aec9f1bcec1cce04bab35246d073c6423c6137bc46d929f92`；`player-720/player.log` `7462d8e1dcf6f2b83cb83bb21069c37cc5387e32600db9b24833935c8bec43af`；`player-768/player.log` `40d2cd78917042d4c02edd6bf4668bae5ba0a7c690d271cdb88e3fa6d2df6676`。
- `E/input-fingerprints.json` 记录 38 个验收输入的指纹，文件 SHA-256 为 `b29728af597a9dba080269c038e003f904bfc6e3041c0a8238bcad2af502aa1e`。Player 两个暂存工程各 11 个夹具文件逐字节指纹差异为 0。
- `task_2880787f` 可复用 `C/me-editor.exe`、候选清单、`E/editor.log`、`E/editor-isolated/editor.log` 和两张 Player 贴底离屏图。退修入口为按键到脚本的 F06 路径、Editor 万行会话初始化、抓帧尺寸、组合探针栈溢出、旧输入焦点和同槽跟焦。修复后的候选需复跑本单门禁。

## 跨包测试

- `cargo test --locked --offline -q -p me-ui --test virtual_list` 退出 0，8 项通过。几何／复用算法实扫 85,671 个位置，0～599690 px，步长 7.0 px，峰值 active=8、total=8，每次 free≤4，末行存在。该结果是算法测试证据，正式 Editor Game 全行程仍按 VL-04 失败登记。
- 子 QA 的 `90102ca` 基线回执位于 `docs/test-records/subtask_45d6f9cc.md`。复算 7 份日志均与回执 SHA-256 相同，包含 8 项算法、7 项运行态、5 项历史归档、3 项脚本、2 项场景脚本和 1 项固定步 Tab 通过；同槽跟焦探针退出 101。按 ArrowDown 后实测焦点仍在 d 行的输入框，预期 e 行同槽并最小滚动 25 px，滚动断言尚未到达。复现：`cargo test --locked --offline -q -p me-ui-bridge --test canvas_virtual_list_runtime --config profile.test.package.me-script.opt-level=1 cross_row_navigation_preserves_the_control_slot`。固定步 Tab 用例和完整 Shift+Tab、实体删除后跟焦属于不同覆盖范围。
- 提交首份退修回执时，`318231b` 源级桥接、归档、脚本与固定步 Tab 的补跑仍在受管队列，以下验收结论已可由冻结二进制的实际结果判定。

## 同候选渲染纹理并测

- `task_d77c1f64` 的旧回执候选为 `3ab8d0f`。本轮用 `C/me-editor.exe --nographics --verify-camera-render-texture "$E/camera-render-texture"` 实测 `318231b`，退出 1。架构、资产及夹具自检分别退出 0，日志 `arch.log`、`assets.log`、`rt-fixtures.log`。作者报告在 `E/camera-render-texture/authoring-report.json`。
- CRTU-01 架构、资产通过，零空闲显存未独立测量；02～05 已覆盖资产草稿应用、作者绑定、竞争和 Sprite 恢复子断言，03 的 S1-A 隔离两档通过；06 双尺寸 S1-B 的 P1-06/07/11 预期蓝/蓝/珊瑚，实测均为 [10,60,30]；07 S2-1 基准通过，S2-2 恢复像素 P2-05 预期白、实测黑；08 S2-3 清屏及 S2-4 的白块恢复失败；09 Editor S2-5 棋盘格失败，Player 两档均退出 1、报 `MissingRenderTexture` 且无 PNG；10 作者态写盘阻断断言通过，S1-Stop 两档在前置 Resize 断言失败；11 作者窄栏报告三档各 24 控件、裁切与重叠均为 0，S2-1 生成 Frame Debugger 证据；12 四对像素完全相等，八对缺 Editor 抓帧。
- Player 用 `python -B scripts/generate-camera-render-texture-fixtures.py --project <临时项目> --state <状态>` 生成各独立场景，再用 `C/me-player.exe --project <临时项目> --frames 2 --width <宽> --height <高> --headless-capture <PNG>`。六合法状态 × 两尺寸共 12 次退出 0；`E/compare-rt.py` 双端全画幅核对退出 1，`E/rt-image-comparison.json` 中 S1-A、S2-1 各两档 MAE_RGB=0、MaxChannelDiff=0。详细证据可供 `task_d77c1f64`、`task_e0a87178` 引用。
- 自动执行策略拒绝递归删除本单 14 个渲染纹理临时 Player 工程。约 300 KiB 生成工程留在工作树忽略目录 `tmp/docs-artifacts/testing-batches/camera-render-texture/`，未入版本。
