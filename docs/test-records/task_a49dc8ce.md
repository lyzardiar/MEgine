# task_a49dc8ce | Animator 二维方向混合树侧栏全名提示

按 [BT2D-03](../designs/animator-blend-tree-2d-directional.md) 修复 `b9a2437:docs/test-records/task_888034f9.md` 记录的长名提示缺失。

- `crates/me-editor/src/inspector_anim2d_blend/ui.rs` 使用方向 Clip、Center Clip、X／Y Float 按钮的实际标签宽度判断是否截断。键盘焦点和指针悬停复用现有提示节点。提示使用原始标签文本，超出编辑器宽度时换行，靠近底边时向上展开。
- `crates/me-editor/src/kit.rs` 复用编辑器字体度量计算提示换行高度。
- `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar.rs` 在每档宽度的 300 px 高视口用 Tab 和指针命中分别触发四类提示，检查节点名、完整文本、可见边界和命中透明。探针还检查滚入、Tab 顺序、Shift+Tab、XY 合法排序与非法反馈、删除及撤销。长名通过临时 Controller 副本注入。

## 复现命令

```powershell
$out = 'tmp/docs-artifacts/task_a49dc8ce/sidebar'
cargo run --locked --offline -q -p me-editor -- --nographics --project . --verify-animator-blend-tree-2d-directional-sidebar $out
git diff --check
```

## 验证结果

增量 Debug 无头探针退出 0。两档视口分别断言方向 Clip、Center Clip、X Float、Y Float 的 Tab 聚焦与鼠标悬停。16 次均命中 `AnimBt::tooltip`，文本逐字相等，提示框在视口内且透明通行命中测试。

| 侧栏宽度 | 提示断言 | 第四行 Clip 聚焦滚动量 | Center 提示高度 | 删除第四行后的焦点 |
| --- | --- | --- | --- | --- |
| 228 px | 8／8 | 182 px | 39 px | `Input_AnimBtDirX_2` |
| 200 px | 8／8 | 182 px | 39 px | `Input_AnimBtDirX_2` |

两档均通过 XY 同射线拒绝和 Esc 恢复、合法排序后的焦点与 Tab、Shift+Tab 从 Add Direction 回到删除和 Clip、单笔删除与 Undo。既有探针中的保存重开、Center 清除恢复、XY 轴互换、切换树类型和 Play／Pause／Stop 断言通过。`git diff --check` 退出 0。

JSON 和离屏帧存于共享主工作区的 `tmp/docs-artifacts/task_a49dc8ce/sidebar/{228,200}/`。查看 `long-x`、`long-y`、`long-center`、`short-long-name` 及各自的 `-hover` 报告。目录内 `json-sha256.txt` 的 SHA-256 为 `6b440d7359f83760082e50802ed68f20333a879e6a1a8525a5fe0bd18f99b274`。

## 待批次验证

冻结 Release 候选上的集成视觉走查随批次执行。本次风险集中在编辑器提示层的尺寸、遮挡和输入命中。资产、Cook 与 Player 运行路径无变更。
