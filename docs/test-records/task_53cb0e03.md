# task_53cb0e03｜2D 车轮关节 Inspector 与悬挂轴 UE

- 变更路径为 [UE 规范](../designs/wheel-joint-2d-ue.md) 和本任务记录。对照 [获批物理规格](../designs/wheel-joint-2d.md) 与 [2D 关节共用界面](../designs/physics-2d-joints-ue.md)。
- 验证范围为 12 个作者字段、规范链接、WJ2-UE-01～07 编号及 WJ2-UE-05～07 的镜像坐标真值。
- 本次以 `python -` 执行下方内联校验，退出码 0。核对了自动捕获、零位、轴向位移和折线端点。暂存差异检查使用 `git diff --cached --check`，退出码 0。用 `git diff --cached --name-status -- docs` 确认仅暂存本任务两份 Markdown，退出码 0。
- 待批次验证 WJ2-UE-01～07。共享验证单需提供同一个 Windows Release Editor 候选、源码提交、可执行文件 SHA-256 和无头回放命令。物理与生产 Cook 仍由实现候选按 WJ2-01～07 验证。本次为纯文档变更，无运行验收结果。
- 实现风险集中在 200 px 栏的焦点可见性、稳定 ID 恢复，以及镜像下轴向与锚点换算的区别。离屏回放证据写入 `tmp/docs-artifacts/<走查任务ID>/`。本次内联校验未写临时产物。

在仓库根目录用 PowerShell 执行以下命令。

```powershell
@'
from pathlib import Path
import re

path = Path("docs/designs/wheel-joint-2d-ue.md")
spec = Path("docs/designs/wheel-joint-2d.md")
ue, contract = (file.read_text(encoding="utf-8") for file in (path, spec))
fields = set(re.findall(r'^\| `([a-z_]+)` \|', contract, re.M))
assert len(fields) == 12 and all(f"`{field} =" in ue for field in fields), fields
assert re.findall(r'^\| WJ2-UE-(\d\d) ', ue, re.M) == [f"{i:02d}" for i in range(1, 8)]
for link in re.findall(r'\]\(([^)]+\.md)\)', ue):
    assert (path.parent / link).is_file(), link

def world_a(a):
    return (4 - 2 * a[0], 5 + 3 * a[1])

def local_b(q):
    return ((q[1] - 2) / 2, -(q[0] - 1) / 4)

def world_b(b):
    return (1 - 4 * b[1], 2 + 2 * b[0])

a = world_a((1, 1))
b = world_b((2, 0))
axis = (-1, 0)
x = sum((a[i] - b[i]) * axis[i] for i in range(2))
p = tuple(b[i] + x * axis[i] for i in range(2))
assert (a, local_b(a), local_b(world_a((2, 1))), b, x, p) == ((2, 8), (3, -0.25), (3, 0.25), (1, 6), -1, (2, 6))
print("PASS: 12 fields, 7 cases, Markdown links and WJ2-UE-05/06/07 fixture values")
'@ | python -
```
