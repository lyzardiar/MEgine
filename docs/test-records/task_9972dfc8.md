# task_9972dfc8｜2D 区域定向力规格

- 变更路径为 `docs/designs/physics-2d-area-force.md` 和 `docs/designs/physics-2d.md`。
- 本轮以 `python -` 从标准输入运行有理数复算。读取 Markdown 中 AF-01 与 AF-02 的表格，从初始位置按 60 m/s 和 1/60 s 计算各步采样位置，用区间相交计算命中，以力、质量和步长计算速度增量。核对了 AF-01 的 42 个速度单元、AF-02 的 16 个速度单元与 8 个位置标签，以及基线规格回链。退出码 0。
- `git diff --check` 与暂存后的 `git diff --cached --check` 退出码均为 0。
- 待下游实现与批次验证 AF-01 至 AF-05。关键风险为查询几何晚于变换更新、分片重复冲量、归档升版遗漏历史读取路线。没有编译、引擎运行或抓帧证据。本轮未生成原始产物，后续 QA 证据放在 `tmp/docs-artifacts/`。
