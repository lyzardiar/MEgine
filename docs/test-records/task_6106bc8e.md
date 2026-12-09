# task_6106bc8e · Canvas 脚本同级排序

## 变更与检查范围

- `docs/designs/canvas-script-sibling-order.md` 定义运行态 API、排序提交、布局与输入同步、Play 隔离及 CSO-01 至 CSO-13。
- 静态核对覆盖 `crates/me-ecs/src/hierarchy.rs`、`crates/me-editor/src/canvas_ops.rs`、`crates/me-editor/src/scene_ops.rs`、`crates/me-scene/src/format.rs`、`crates/me-scene/src/format/spawn.rs`、`crates/me-ui-bridge/src/canvas.rs`、`crates/me-ui-bridge/src/canvas_input.rs`、`crates/me-ui-bridge/src/canvas_pointer.rs`、`crates/me-ui/src/pointer.rs`、`crates/me-script/src/sdk_behavior.d.ts`、`crates/me-script/src/host_api.js` 和 `crates/me-script/src/host_api/` 下的分派与暂存模块。

## 本次快速检查

- Python 独立复算通过，退出码 `0`。13 个连续验收编号、7 组顺序与 49 个像素采样值、4 个 Click 判定、单成员钳制和成员变动后钳制均符合规格。
- `git diff --cached --check` 和 `git diff --cached --name-status -- docs` 退出码均为 `0`。暂存范围仅含本规格与本记录。

在仓库根目录执行以下 PowerShell 命令可复算表内核心真值。

```powershell
@'
from pathlib import Path
import re

spec = Path("docs/designs/canvas-script-sibling-order.md").read_text(encoding="utf-8")
assert re.findall(r"(?m)^\| (CSO-\d+) \|", spec) == [f"CSO-{i:02}" for i in range(1, 14)]

def move(order, target, index):
    remaining = list(order)
    remaining.remove(target)
    remaining.insert(max(0, min(index, len(remaining))), target)
    return "".join(remaining)

spans = {"A": (32,112,"红"), "B": (64,144,"蓝"), "D": (192,272,"绿"), "E": (224,304,"黄")}

def pixel(order, x, y):
    hits = [n for n in order if n in spans and spans[n][0] <= x < spans[n][1] and 48 <= y < 112]
    return (spans[hits[-1]][2], hits[-1]) if hits else ("黑", None)

cases = [
    ("ABCDE", "ABCDE", ("蓝","B"), ("黄","E")),
    (move("ABC","B",-(2**53-1))+"DE", "BACDE", ("红","A"), ("黄","E")),
    (move("ABC","A",2**53-1)+"DE", "BCADE", ("红","A"), ("黄","E")),
    (move("ABC","B",1)+"DE", "ABCDE", ("蓝","B"), ("黄","E")),
    ("ABC"+move("DE","E",0), "ABCED", ("蓝","B"), ("绿","D")),
    (move("ABC","C",0)+"DE", "CABDE", ("蓝","B"), ("黄","E")),
    (move(move("ABC","B",0),"C",0)+"DE", "CBADE", ("红","A"), ("黄","E")),
]
for order, expected, p, q in cases:
    assert order == expected
    assert (pixel(order,80,80), pixel(order,240,80)) == (p,q)
    assert [pixel(order,x,80)[0] for x in (40,136,200,296,160)] == ["红","蓝","绿","黄","黑"]

def click(press, release):
    return [press] if press is not None and press == release else []

assert [click(*pair) for pair in [("B","A"),("A","A"),("B","B"),(None,"B")]] == [[],["A"],["B"],[]]
assert move("A","A",-1) == move("A","A",999) == "A"
assert move("AC","A",2) == "CA"
print("13 case IDs, 49 pixel samples, 4 click assertions passed")
'@ | python -X utf8 -
```

## 待实现后验证

本轮为纯规格交付，运行时 API、测试夹具和抓帧均未执行。后续批次按 CSO-01 至 CSO-13 执行 QuickJS 与 Web 共享脚本验收、Editor 无头 Play/Stop 回放和 Player 离屏取样。优先验证 CSO-06 与 CSO-10 的同帧连续输入和脚本提交边界。运行时风险是输入路由使用旧布局或下一回调读到旧索引。计划记录帧版本、脚本返回、捕获 ID 和 Click 序列至 `tmp/docs-artifacts/task_6106bc8e/`。本轮复算输出在命令标准输出中，无本地抓帧或测试数据文件。
