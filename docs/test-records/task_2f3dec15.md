# task_2f3dec15｜2D 折线规格与执行交接

- 变更路径为 `docs/designs/line-renderer-2d-round3.md` 与本记录。
- 环境为任务隔离分支 `agentcrew/task_2f3dec15`，规格核查基线为 `e3ba835`。已读取现有拖尾描边、提取与世界排序流、场景归档和 Editor 事务入口。通过 `git cat-file -e origin/agentcrew/task_13f171e4:<路径>` 核实 SpriteShape 候选 `d6e4236` 的 `crates/me-base/src/spline_shape_2d/stroke.rs` 和 `crates/me-render/src/sprite_shape_pass/projection.rs`，退出码均为 0。候选祖先检查退出码为 1，规格中的绘制路线不依赖该候选先合入。
- 用 PowerShell here-string 管道执行 `python -` 校验规格章节、LR-01～07 编号、四个当前工作区复用路径，并按 §5 像素中心公式核验 LR-01／02 的平帽、线宽、闭合边、斜接、锐角限值及半透明 sRGB8 真值，最终退出码为 0。首次路径断言发现规格中的 `frame_2d.rs` 引用省略目录，已补全后重跑通过。
- 本次为纯规格交付。程序实现后执行 LR-01～07 的定向检查、Editor 作者回放、旧归档迁移和共享 Release 双端像素对拍。本次没有生成运行产物。正式复现入口与证据目录见规格 §5。
