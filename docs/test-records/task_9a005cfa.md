# task_9a005cfa · 2D 恒力规格与轨迹真值

## 交付与核对范围

- `docs/designs/constant-force-2d.md` 定义作者字段、固定步顺序、刚体资格、休眠、异常值、兼容和生产 Cook 验收。用例为 CF2-01～CF2-11。
- 核对 Unity 6 Constant Force 2D 文档，以及 MEgine 当前脚本速度命令、关节马达、区域力、表面效应器、物理调度、场景归档和 Windows Cook 路径。源文件入口在规格第 1、3、4 节。

## 本次快速检查

| 命令 | 范围与实际结果 | 退出码 |
| --- | --- | --- |
| `python tmp/docs-artifacts/task_9a005cfa/verify_truth.py` | 检查 CF2 编号，独立复算 CF2-01～09 的数值见证。CF2-03 五行表格最大舍入差 `4.91e-10`。 | `0` |
| `git diff --cached --check` | 检查暂存文档的空白错误。 | `0` |
| `git diff --cached --name-status -- docs` | 核对暂存区只含本任务规格与记录。 | `0` |

本地产物为 `tmp/docs-artifacts/task_9a005cfa/verify_truth.py` 和 `tmp/docs-artifacts/task_9a005cfa/verify-truth.log`。

## 待批次验证

本次为纯规格交付。组件、作者事务、归档迁移和双端探针需实现后执行 CF2-01～CF2-11，命令与判定见规格第 5 节。风险集中于同一步质量属性同步、求解器角度采样时机和历史二进制布局。数学核对未运行引擎，也未执行生产 Cook。
