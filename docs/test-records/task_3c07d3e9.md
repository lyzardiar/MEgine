# task_3c07d3e9 Animator 二维对账

- 基线：`0a8a950304706719c4e796d811f61159cefa98b8`。
- 变更：`scripts/verify-animator-blend-tree-2d.py`、`scripts/test-verify-animator-blend-tree-2d.py`。仅 QA 脚本，未修改业务代码。
- 范围：规格 BT2D-04 主序列 F0～F9，先逐端校验独立静态真值与外部身份清单，再比较两端。输入为脚本模块说明中列出的 BT1 风格规范化 JSON；尚未与二维程序实际 trace 对接。
- 检查：`python scripts/test-verify-animator-blend-tree-2d.py -v`，退出码 0，9 项通过；包含缺步、重复步、超差、事件增减和顺序、身份及非有限数。
- 未完成：过渡、退出截断、打断、独立采样、无中心、跨缝、缺轨、异常轴完整矩阵、重复运行对比；正式夹具身份格式和真实双端 trace 的转换及候选实测。当前脚本成功只代表主序列，不能作为 BT2D-04/05 完整通过证据。
- `python -m unittest discover -s scripts -p test-verify-animator-blend-tree-2d.py -v` 不适用于带连字符的测试文件名，实际发现 0 项，不能计入通过。
- 原始证据：本次仅控制台输出；正式候选产物待共享验收写入 `tmp/docs-artifacts/`。

## 返工补充

- 新增径向与角度采样、无中心零向量、大扇区、缺轨、过渡、退出截断和打断的规格显式检查点；每例检查连续步号，不允许仅提交主序列。双端完整行仍互相比对；未列入真值检查点的变体步骤尚无逐端独立真值，不能算完整通过。
- `python scripts/test-verify-animator-blend-tree-2d.py -v`：退出码 0，11 项通过，包含缺变体拒绝和过渡位置超差。
- 当前源码 `rg -n 'blend_tree_2d_directional|2d-directional|2d_directional' crates assets -g '*.rs' -g '*.ron'` 未找到二维功能或 trace 实现，退出码 1；不能将当前规范化输入直接当作程序实际接口。
- 已检查 `G:/work/github/MEgine/tmp/shared-release-candidates/92e9e49/candidate.json`，其源码为 `92e9e49b09e8b9963f34e18b61fb693235c19cfc`，属于前置一维候选，不能作为二维候选；本次未进行双端运行。
- 待补：每个变体每步独立真值（含权重、时钟、事件与冻结源）、缝边近等权与异常轴矩阵、真实程序 trace 适配、固定 Release 候选及双端实测。当前输入 schema 仅是脚本暂定接口，须与程序交付逐项对齐。
