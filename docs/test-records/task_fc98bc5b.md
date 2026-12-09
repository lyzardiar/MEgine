# task_fc98bc5b｜Hub 置顶视觉走查

HPIN-06 四档签收通过。范围为 Windows x64 Release 冻结候选 `71bcbdde3b31c468c9f19034010b547403ce791a`。未发现需整改的命中、文字、焦点或工程目标问题。

## 变更与判定依据

- 本单只新增此记录。依据 `docs/designs/native-hub-project-pinning-round3-ue.md` §3 和 `docs/designs/native-hub-project-pinning-round3.md` 的 HPIN-06。
- 对照候选的 `crates/me-hub/src/headless_pinning.rs`，区分正式布局命中探针、派发输入和截图记录。中心点来自实际点击路径。距左边 3 个逻辑像素的内侧点来自命中探针。
- 比对 QA 清单中的 Hub SHA-256，实测为 `a5d644a7daaa82be9b54951742846c630c30d119450c36512f4397a5c8634c10`。清单位于 `G:/work/github/MEgine/tmp/shared-release-candidates/71bcbdde/task_68c6e3e4/candidate.json`。

## 逐档签收

矩形为物理像素 `(x, y, 宽, 高)`。各行菜单矩形取长中文工程 A 置顶前的 `pin-menu.png` 对应节点。输入行号从 1 开始。

| 逻辑窗口 | Pinned Only 矩形 | Pin Project 矩形 | 命中探针数 / 原帧数 | 置顶 Enter / 取消置顶 Space 轨迹起始行 | 判定 |
| --- | --- | --- | --- | --- | --- |
| 1120×720 @ 100% | (468, 54, 104, 27) | (265, 277, 104, 24) | 53 / 8 | 112 / 182 | 通过 |
| 680×560 @ 100% | (281, 86, 104, 27) | (149, 288, 104, 24) | 64 / 10 | 139 / 209 | 通过 |
| 640×480 @ 100% | (241, 86, 104, 27) | (109, 288, 104, 24) | 64 / 10 | 141 / 213 | 通过 |
| 640×480 @ 150%（物理 960×720） | (362, 128, 156, 41) | (164, 432, 156, 36) | 64 / 10 | 141 / 213 | 通过 |

- 工具栏。四档搜索框与 Pinned Only 同行。Tab 从搜索框到 Pinned Only，再到宽档的 Add Existing 或三档窄窗的 Refresh。Shift+Tab 回到 Pinned Only。Enter、Space 分别切换一次。中心和边缘命中同一控件。抽检开态原帧，勾选、粉色焦点描边和搜索词同时可辨。
- 行菜单。鼠标及键盘均能打开工程 A 的菜单。触发器之后依次为 Pin、Player、Cache、Reveal、Remove。Esc 返回原工程触发器。原帧可辨 Pin Project、Manage Cache 和主要行操作，长中文名称按可用宽度裁切。缺失置顶工程仍显示 Relocate…，菜单提供 Unpin Project，Manage Cache 禁用。发现行保留 Import，菜单没有置顶操作。三档窄窗的展开详情轨迹记录了 Pin 命中，折叠详情并打开 Add 时，两项导入入口和 Pinned Only 均可命中，工程 A 的行菜单触发器仍在焦点环中。两个 640×480 档均有实际列表滚动动作。
- 重排及隐藏。Enter 置顶工程 A 后，从原第 3 行移至第 1 行，焦点由 `ProjMenuPin_2` 返回 `ProjMenu_0`。焦点根和选中根仍为工程 A，行菜单已关闭。置顶标记可辨识且无点击动作。仅看置顶时用 Space 取消当前行置顶，菜单与详情目标清空，滚动回起点，焦点回到 Pinned Only。候选对后续 Enter、Shift+Enter 断言没有新增启动尝试。
- 搜索与空态。名称词命中工程 A，路径词命中工程 B。`No pinned projects yet` 提供 `Show All Projects`。`No pinned projects match your search` 同时提供 `Clear Search` 和 `Show All Projects`，分别验证保留筛选和保留搜索词。

## 证据与复现

QA 原件根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_9457622a/hpin06-71bcbdde/hpin06-0791b003e1ed3eb2c0a5272d0d9a9c9d/`。各档子目录为 `1120x720-100`、`680x560-100`、`640x480-100`、`640x480-150`，均含 `trace.ronl`。重点帧为 `toolbar-filter-on.png`、`pin-menu.png`、`reordered-focus.png`、`missing-pinned.png`、`discovered-menu.png`、`path-search.png`、`no-pinned-projects.png`、`no-pinned-search-match.png`。窄档还含 `expanded-details-menu.png` 和 `folded-details-add-menu.png`。

```powershell
$c = 'G:/work/github/MEgine/tmp/shared-release-candidates/71bcbdde/task_68c6e3e4'
Get-FileHash "$c/me-hub.exe" -Algorithm SHA256
$r = 'G:/work/github/MEgine/tmp/docs-artifacts/task_fc98bc5b'
& "$c/me-hub.exe" --state-dir "$r/replay-state" --verify-hub-pinning-ui "$r/replay"
```

QA 原离屏命令退出 0。本单复用原轨迹，Python 复核 38 张 PNG 的完整性及物理尺寸、245 条命中探针、四档前后输入与焦点根，均通过，退出 0。按尺寸和体积检查后，将筛选开态和 Pin 菜单分别缩成两组四档对照图作人工抽检。本地对照图位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_fc98bc5b/`。本单无需补测或复建。签收限于冻结候选的 HPIN-06，工程进程启动沿用 QA 的 HPIN-07 独立验收。
