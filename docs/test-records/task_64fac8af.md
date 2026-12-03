# task_64fac8af · 3D CPU 粒子首版规格

- 变更路径为 `docs/designs/particles-3d-cpu-billboard.md` 和本记录。基线 `a5086ad`，查阅路线图 §3.9／Phase 3C、2D 粒子 §1–5、CPU 模拟、3D Forward 绘制与场景归档入口。
- 使用 PowerShell here-string 传入 `python -` 执行规格静态检查和独立有理数推演。退出码 `0`，检查 5 节、6 个用例、Markdown 相对链接目标、P3D-01 的六个计数采样点与出生序号 `0,1,4`，以及 15/s 循环首发在 F4。结果用于核对规格期望值。
- 提交前执行 `git diff --cached --check` 与 `git diff --cached --name-status -- docs`。此次为纯文档交付，未执行 Cargo、离屏运行或构建，未生成本地抓帧与构建证据。
- 待测为 P3D-01～06 的实际运行验收、当前集成版本的历史归档解码、统一透明排序和空路径像素回归。QA 共享候选目录为 `tmp/shared-release-candidates/<shortSha>/`，原始回执归入 `tmp/docs-artifacts/`。本任务不单独计入功能测试批次。
