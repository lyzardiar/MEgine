# task_ec440f35｜2D 虚拟相机设计交付

- 变更路径为 `docs/designs/camera-virtual-2d.md` 和本记录。规格覆盖优先级与平局、固定步混合、打断及后备取景、Inspector 预览与事务、归档，以及 `VC-01`～`VC-05`。
- 审查 `docs/designs/camera-follow-2d.md` §2–5、`docs/designs/camera-stack-2d.md` §1–6、`crates/me-scene/src/camera_follow_2d.rs` 和 `crates/me-render/src/frame_camera.rs` 的接口边界。
- 定向检查用 Python 标准库 `fractions.Fraction` 按规格 §2 的线性插值从各段打断起点独立复算 §4 的 15 行状态与坐标，再用目标高度除以两倍半高推导 F2–F4 的 5 个像素坐标；同时检查两份上游文档路径及 5 个验收编号。退出 0，全部匹配。`git diff --cached --check` 作为提交前差异校验，`git diff --cached --name-status -- docs` 核验仅暂存这两份 Markdown。
- 待批次验证 `VC-01`～`VC-05`。实现和夹具合入后，候选命令、核验项与原始证据路径见规格 §5，双端结果待 QA 实跑。风险集中在同帧跟随与呈现的取样顺序，以及 Base 投影更新与 Canvas 布局／输入是否共用同一帧快照。
- 本轮只校验文档与数学真值，无离屏输出。运行证据预定写入 `tmp/docs-artifacts/task_ec440f35/`。
