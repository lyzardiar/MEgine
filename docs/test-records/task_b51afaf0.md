# task_b51afaf0 · RigidBody2D 固定步显示插值规格

## 变更范围

- `docs/designs/rigidbody-2d-interpolation.md` 定义运行采样、相机、权威隔离、归档与 RI-01–08 双端夹具。
- `docs/designs/physics-2d.md` 增加插值规格入口。

## 本次检查

- `python tmp/docs-artifacts/rigidbody-2d-interpolation/check-oracles.py` 退出码 `0`。验证 15 个显示采样点、最短角与半圈分支、瞬移及唤醒数值、射线／重叠的解析几何、相机阻尼算术、文档链接与用例编号。
- `git diff --cached --check` 与 `git diff --cached --name-status -- docs` 退出码 `0`。暂存区只包含本任务的规格、上游入口及本记录。
- 本地验证脚本和输出在 `tmp/docs-artifacts/rigidbody-2d-interpolation/`，输出文件为 `spec-check.txt`。

## 待实现与候选验证

本任务交付设计文档。待程序接入后按规格 §5 的无头 Editor／Player 命令执行 RI-01–08 和跨包回归。重点验证补步期间真实事件顺序、相机和刚体在实际 RenderExtract 的同帧结果，以及冻结旧归档的迁移。几何与算术检查不作为 Rapier 或渲染运行证据。
