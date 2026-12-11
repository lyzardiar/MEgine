# task_82c18d8a · 3D 导航链接作者操作走查

## 箭翼修复复验

**集成 Editor 复验通过。** NL3-U01～U07 全部通过，回放和像素检查均退出 `0`。生成的 `12` 张 `880×640` 离屏帧与签收帧 SHA-256 逐张一致。首次走查发现的缺翼已复验关闭。

- 集成 Editor 源码提交 `d3251982646ca3b1fe434678aba772aabb389c65`，包含签收的修复 `da2c3fa9565076f8c55bb07b6f2a30f7c1745325`。复验依据为 [箭翼修复 QA 记录](task_bc3a2336.md) 与 [UE §5](../designs/navmesh-link-3d-ue.md#5-实现后无头验收)。沿用 `crates/me-editor/src/headless_nav3d/narrow/link.rs` 的无头回放和 `scripts/check-navmesh-link-3d-pixels.py` 的合成帧检查。
- 签收候选证据复核匹配帧清单 `12/12`，原始关键帧的像素检查 `5/5` 通过，退出 `0`。用下方首次走查的 U04、U05 帧做对照，两个双向箭翼区域均为 `0/0`，脚本按预期退出 `1`。原始签收帧和旧帧均保留。
- 抽检签收候选的 `nl3-u04-both-ways.png` 和 `nl3-u05-invalid-end.png`。双向帧的两枚相反箭头和 `Ready · Both Ways` 可辨认。终端失效帧保留起端投影，显示 `End cannot project · No projection in range`，通行箭头清除。
- 复验产物目录为 `tmp/docs-artifacts/task_82c18d8a/arrow-retest-d325198/`。候选帧复核见 `qa-evidence-verification.txt`，旧帧对照见 `baseline-pixels.txt`。

```powershell
$stage = 'G:/work/github/MEgine/tmp/docs-artifacts/task_82c18d8a/arrow-retest-d325198'
cargo run -q -p me-editor --message-format=short -- --verify-static-navmesh-3d $stage --nographics --nav-link-ui --nav-ui-frames
python scripts/check-navmesh-link-3d-pixels.py $stage
```

| 用例 | 集成复验结果 |
| --- | --- |
| U01 窄栏 | 200 px 三轴逐行、焦点顺序、折叠和快捷键隔离通过。 |
| U02、U03 端点 | 世界轴拖拽正确反算局部坐标，释放提交一笔。Esc、指针离开和切换选择取消后均零提交。 |
| U04 方向 | 同视角像素检查确认单向仅一枚正向箭头、双向两枚、反向路径仅一枚反向箭头。短段保留 `S ↔ E`。Game Gizmos 与 Preview3D 隔离通过。 |
| U05 失效反馈 | 陈旧网格保留两枚箭头和 `Out of Date`。终端投影失败后保留起端投影与失效文案，两处箭翼区域均为 `0/0`。状态优先级、闭边界和同距决胜回放通过。 |
| U06 撤销重做 | 三笔作者修改按序 Undo／Redo，取消与无效输入保留重做项。 |
| U07 重开 | RON、二进制、Prefab 覆盖与旧档重开通过。Play／Pause／Step 保持只读，Stop 恢复历史。 |

| 复验证据 | SHA-256 |
| --- | --- |
| `me-editor.exe`，运行后共享缓存指纹 | `e67d6c4b945d909eaa5a09ecc0d367c7fb04c4c2114c93bc5a21c0bb06c3436a` |
| `author-replay.log` | `340050c6bb57c4ae6c3e3a68cce3b5e4f5c256aba8a1559497430283ce4ec057` |
| `direction-pixels.txt` | `0ecc4e3933989e2e8f5175007b45490df24290a211032870010386f480f8006b` |
| `frames.sha256` | `89665842d2a94d614120b9bb5a32ccbdc9b7e50bab529d73735c45c482a01404` |

## 首次走查基线

- 集成 Editor 源码提交 `201f62f796ee5b57b0a6cd4934fe76e506167b8e`。包含程序交付 `e15766a9641da4dcad952f24a22544de0657c12e`。
- 验收依据为 [3D 导航链接 UE §5](../designs/navmesh-link-3d-ue.md#5-实现后无头验收)。回放入口为 `crates/me-editor/src/headless_nav3d/narrow/link.rs`，离屏画面经 `crates/me-editor/src/headless_nav3d/views.rs` 的窗口合成器生成。
- 本任务提交本记录。原始日志、抓帧和重开夹具保存在主工作区 `tmp/docs-artifacts/task_82c18d8a/`。

### 首次走查结论

集成 Editor 无头回放七项通过，退出 `0`，生成七张 `880×640` 离屏帧。离屏走查发现 **NL3-U04 双向箭头不可见**，同一现象也出现在 NL3-U05 的陈旧网格状态。方向视觉验收失败。运行使用 Windows Debug Editor、AMD Radeon RX 6800 XT 和 Vulkan。

| 用例 | 实测结果 |
| --- | --- |
| NL3-U01 窄栏 | Inspector 内容宽 `200` 逻辑 px。XYZ 逐行，13 个焦点控件宽度均至少 `20` px。正逆 Tab、焦点自动滚动、折叠跳过正文、键盘关闭方向选择及数值输入屏蔽 Scene 快捷键通过。抽检 U05 展开的窄栏，起端三轴和投影文案可读。 |
| NL3-U02 端点 | Scene 实际命中世界 X 轴。起端草稿约为世界 `(4.25,0,0)`，释放后的局部值为 `(0,0,0.125)`，投影保留 `(4,0,0)` 和 `poly_id=0`，终端投影为 `(8,0,0)`。拖动保留提交图和历史，释放新增一笔。奇异缩放禁用 Scene 手柄并保留数值编辑。 |
| NL3-U03 取消 | Esc、指针离开回放和切换选择均取消无效起端草稿。取消后的释放为零提交，作者值、有效路径和历史保持，旧选中实体的标记和手柄移除。 |
| NL3-U04 方向 | 双向和单向图元节点、单向反查 `Unreachable`、双向反查 `Complete`、反向查询段 `EndToStart`、短段方向标签节点以及 Game Gizmos／Preview3D 隔离断言通过。最终帧的 `Ready · Both Ways` 可读，投影线上的两枚作者箭头不可见。 |
| NL3-U05 失效 | 禁用、父级失活、网格缺失、坏倍率、起终端失败和短段状态回放通过。非有限端点不生成标记，终端失败保留有效起端投影。闭边界与同距决胜通过。陈旧网格帧的提示可读，`Ready` 状态应保留的通行箭头不可见。 |
| NL3-U06 历史 | Start 三轴原子提交、拖动 End 和切换方向各一笔。Undo／Redo 各三步按顺序回放，路径和图元节点随值刷新。Esc、溢出输入、非法倍率和同值释放保留已有重做项。 |
| NL3-U07 重开 | 单向 L20、倍率 `0.5`、ID `20` 经 RON 和二进制往返。起端重投影到 `(4,0,1)`，烘焙网格字节保持，编辑模式和草稿清除。Prefab 启用覆盖与实例 ID 往返，MSCENE72 旧档无链接且保持干净。Play／Pause／Step 只读，Stop 恢复作者值和历史。 |

### 首次走查视觉缺陷

按下方命令生成 `nl3-u04.png` 和 `nl3-u05.png`。两帧均显示 `Ready · Both Ways`，投影线长约 `150` px，超过双向箭头的 `42` px 显示阈值。像素抽查使用左闭右开的区域 `(467,391)–(519,402)`，覆盖两处预期箭头位置。两帧的浅色像素都只在 `y=395–396` 连成直线，线上下未显示箭翼。原始采样见 `direction-pixels.txt`。

程序复查入口为 `crates/me-editor/src/nav_actions/link/overlay.rs` 的 `arrow`，并核对箭翼进入 UI 绘制的过程。现有回放对方向检查的是命名节点，修复回归需检查合成后的箭翼。复测时分别抓取长段单向、双向、反向查询和 `StaleGeometry`，确认箭头数为 `1`、`2`、`1`、`2`，并保持短段方向文案可读。

### 首次走查复现

在本任务托管工作树执行以下命令。

```powershell
$stage = 'G:/work/github/MEgine/tmp/docs-artifacts/task_82c18d8a'
cargo run -q -p me-editor --message-format=short -- --verify-static-navmesh-3d $stage --nographics --nav-link-ui --nav-ui-frames
```

### 首次走查证据

以下文件位于 `tmp/docs-artifacts/task_82c18d8a/`。`editor-binary.sha256` 记录运行后共享缓存内的 Debug Editor 指纹，未复制可执行文件。

| 文件 | SHA-256 |
| --- | --- |
| `me-editor.exe` | `7fe302d9b35d7b0630f0d796251877f98fd1d36a94799060fbf4be5229d09018` |
| `nav-link-3d-authoring.txt` | `ff668be28a6a412542982cb6adde6fb9374abec2edf31d3cac5d60fe3ceb26bc` |
| `author-replay.log` | `4ff3f7db4999678d0c6cba432fdeadb08c691f67de163f83466b248a0812f2d8` |
| `frames.sha256` | `1143c10da74dbaefc7fd099dc3ecbf450350bfc189b5f0625a9093eec9cf2c0e` |
| `direction-pixels.txt` | `c3847f2d0296aca6e8ff25a1c49a283b50820e4f07504e7e2b2310ac94c04372` |

## 待批次验证

独立 Player 隔离尚未执行。共享验证单需提供同提交 Windows Desktop Release Player 指纹，以及含启用链接和游戏相机的隔离场景，通过 `--headless-capture` 核对成帧无作者图元。Editor Game 与 Preview3D 隔离已由本次回放断言。
