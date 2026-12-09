# task_45b8d9dc · Canvas 脚本强制布局刷新

## 变更与静态核对

- `docs/designs/canvas-script-layout-flush.md` 定义刷新范围、回调内读取、写入预演、布局优先级复用、重入与失败语义，以及 CLF-01 至 CLF-08。
- 核对 `crates/me-script/src/host_api/staging.rs`、`host_api/reload.rs`、`canvas_coordinates.rs` 的回调暂存、提交和只读快照；核对 `crates/me-ui-bridge/src/canvas.rs`、`canvas_nodes.rs`、`canvas_input.rs`、`canvas_content_fit.rs` 的矩形字段、发布和四阶段求解；核对 Editor、Native、Web 的主视图入口 `crates/me-editor/src/game_input.rs`、`crates/me-player/src/canvas.rs`、`crates/me-web-player/src/runner/frame.rs`。

## 快速检查与复算

- Python 复算退出码 `0`。核对 8 个连续用例编号、15 个嵌套矩形、9 个用例中的矩形、2 次坐标及包含判定，以及折行宽度阈值。
- `git diff --cached --check` 与 `git diff --cached --name-status -- docs` 均退出 `0`。暂存范围为本规格和本记录。

在任务工作树根目录执行以下 PowerShell 命令。脚本用夹具的边距、锚点、行高独立计算矩形，并从规格表读取预期值。

```powershell
@'
from pathlib import Path
import re

path = Path("docs/designs/canvas-script-layout-flush.md")
spec = path.read_text(encoding="utf-8")
assert re.findall(r"(?m)^\| (CLF-\d+) ", spec) == [f"CLF-{i:02}" for i in range(1, 9)]

def tuples(row, count):
    pattern = r"\((-?\d+(?:,-?\d+){" + str(count - 1) + r"})\)"
    return [tuple(map(int, item.split(","))) for item in re.findall(pattern, row)]

def row_for(label):
    return next(line for line in spec.splitlines() if line.startswith(f"| {label} "))

def layout(line_count):
    text_h = 20 * line_count
    row_h = 4 + max(12, text_h) + 4
    panel_h = 8 + row_h + 6 + 12 + 8
    return [
        (10, 220 - panel_h, 120, panel_h),
        (10, -8 - row_h, 120 - 2 * 10, row_h),
        (4 + 12 + 4, -4 - text_h, 100 - 2 * 4 - 12 - 4, text_h),
        (-76 // 4, -3 * text_h // 4, 76, text_h),
        (10, -8 - row_h - 6 - 12, 100, 12),
    ]

for lines in (1, 2, 3):
    assert tuples(row_for(f"R{lines}"), 4) == layout(lines)

def local_probe(lines):
    panel, row, text, local, _ = layout(lines)
    left = panel[0] + row[0] + text[0]
    top = sum(rect[1] + rect[3] for rect in (panel, row, text))
    point = (64 - (left - local[0]), 240 - 62 - (top - text[3] - local[1]))
    x, y, width, height = local
    return point, x <= point[0] < x + width and y < point[1] <= y + height

probe_row = row_for("CLF-02")
before, after = local_probe(1), local_probe(2)
assert tuples(probe_row, 2) == [(64, 62), before[0], after[0]]
assert (before[1], after[1]) == (False, True)
assert "包含为 `false`" in probe_row and "包含为 `true`" in probe_row
assert 40 <= 76 < 40 + 8 + 40
assert tuples(row_for("CLF-04"), 4) == [(260, 20 - 10, 16, 10)]
assert tuples(row_for("CLF-05"), 4) == [layout(1)[2], layout(1)[4]]
small = (200, 100 - 20, 60, 20)
large = (200, 100 - 60, 60, 60)
assert tuples(row_for("CLF-06"), 4) == [large, small, large, small]
assert tuples(row_for("CLF-07"), 4) == [small, large]
print("CLF-01..08: 15 nested rectangles, 9 case rectangles, 2 point probes, wrap threshold OK")
'@ | python -
```

## 待实现后验证

- 用同一夹具运行 CLF-01 至 CLF-08，覆盖 QuickJS、Web WASM、Editor Play 无头和 Native Player 无头。记录状态、矩形、快照可见性、求解批次数、回调次数及退出码。
- 重点核对正常帧以外的求解入口是否隔离滚动状态及事件队列。回调故障、第二根求解失败、热重载隔离、主视口重建都需保留可注入的宿主回放入口。
- 本次是规格交付，未执行构建或运行时测试。快速检查仅输出到控制台。后续原始回放产物使用 `tmp/docs-artifacts/task_45b8d9dc/`。
