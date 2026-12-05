# task_3c07d3e9 Animator 二维对账

- 基线：`0a8a950304706719c4e796d811f61159cefa98b8`。
- 变更：`scripts/verify-animator-blend-tree-2d.py`、`scripts/test-verify-animator-blend-tree-2d.py`。仅 QA 脚本，未修改业务代码。
- 范围：规格 BT2D-04 主序列 F0～F9，先逐端校验独立静态真值与外部身份清单，再比较两端。输入为脚本模块说明中列出的 BT1 风格规范化 JSON；尚未与二维程序实际 trace 对接。
- 检查：`python scripts/test-verify-animator-blend-tree-2d.py -v`，退出码 0，9 项通过；包含缺步、重复步、超差、事件增减和顺序、身份及非有限数。
- 未完成：过渡、退出截断、打断、独立采样、无中心、跨缝、缺轨、异常轴完整矩阵、重复运行对比；正式夹具身份格式和真实双端 trace 的转换及候选实测。当前脚本成功只代表主序列，不能作为 BT2D-04/05 完整通过证据。
- `python -m unittest discover -s scripts -p test-verify-animator-blend-tree-2d.py -v` 不适用于带连字符的测试文件名，实际发现 0 项，不能计入通过。
- 原始证据：本次仅控制台输出；正式候选产物待共享验收写入 `tmp/docs-artifacts/`。
