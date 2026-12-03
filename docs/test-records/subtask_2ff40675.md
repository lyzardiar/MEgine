# subtask_2ff40675 LODGroup 双端验收脚本

## 变更

- `scripts/verify-static-mesh-lod.py` 展开 `assets/static-mesh-lod-group/camera-script.json` 原序 23 帧、25 个视图样本，补齐缺失级恢复、投影模式、局部光投影、跨视口冻结、新 RON／BIN 与 MSCENE41／旧 RON，共 64 个目标样本每端。Editor 保留同帧双视口顺序，Player 复用同一计划和 Editor 阶段的项目清单、网格及重开场景。
- 脚本在新证据子目录调度 Editor 无头入口及 Player 正式离屏／Frame Debugger 入口。Player 按每个样本的实际末步重放，避免给长度不同的帧指定固定步数。记录尝试的宿主命令、工作目录、实际退出码、候选提交及 SHA-256。通过 `--candidate` 校验冻结清单的二进制指纹。
- 脚本从实际 `indices` 和 `instances` 范围重算每个 Forward／方向光／局部光 Pass，核对上传索引指纹、稳定 Renderer ID、选级与顺序，并独立解码 RGBA（含 Alpha）计算最大通道差。LD-04 窄视口要求组 Forward 为 0、实际 CSM 为 48，且保留独立接收体。LD-06 验证 TwoSided 管线、局部光及冻结期间另一个视口切至 LOD0 后仍保留原 144 索引。LD-07 分宿主比较新档与原帧、旧 RON 与 MSCENE41 的顺序、范围及像素，并核查作者探针的单笔 Undo、预览零笔、稳定缺失／重连和 Stop 恢复。
- `scripts/test-verify-static-mesh-lod.py` 提供模拟宿主的正反例。运行 Python 脚本需要 Pillow 和 blake3。

## 本次快检

- `python -B scripts/test-verify-static-mesh-lod.py -v` 最终退出 `0`，13 项通过。首轮夹具初始化因普通样本缺省 `two_sided` 而退出 `5`，已将默认值写入共用计划。最终正例跑通模拟双端各 64 个样本和 27 次重开对照。反例拦截缺帧、乱序、双视口分帧、额外 Draw、索引范围和指纹错误、Pass 汇总偏差、LD-04 窄视口漏 CSM、LD-06 错误管线和冻结范围、旧档顺序变化及 1 LSB Alpha 差。测试日志 SHA-256 `e3186a34e0ceb1335f732241ba7bd33be6240a49545e8a11edb3f0cf0323d088`。
- 读取已归档的 `task_bb566e72-7eaf8e7/ld-07-editor-report.json`，通过 5 组、301 步作者回执对账。按 `task_8737babd/release-ac50294/candidate.json` 校验两份冻结可执行文件 SHA-256，匹配 2 份。检查退出 `0`，`archived-input-check.json` SHA-256 `ea3832e4e3d06ba34ccfdc4d4230834ad00640fab2fabe4507fd551e3d80256b`。
- `plan-preview.json` SHA-256 `bb8286ac71e373fc1c62e9d62f9c3f12cbbb7b2f4be618d5b8c738aeb10e6c2a`。旧 Cube 的 36 个实测索引 SHA-256 与上游 `cube.bin` 索引尾段一致。证据位于主工作区 `tmp/docs-artifacts/static-mesh-lod/subtask_2ff40675/`。

## 待候选验证

由 `task_8737babd` 在包含两端计划入口及几何取证的同提交 Release 候选上运行。此轮动态正例使用模拟报告和真实 PNG 解码，归档核查使用已有实机回执。新候选的真实 DrawIndexed、CSM 与末步像素结论以正式矩阵为准。

```powershell
crew-build -- python -B scripts/verify-static-mesh-lod.py --editor <Editor.exe> --player <Player.exe> --candidate <candidate.json> --output tmp/docs-artifacts/static-mesh-lod
```

每次运行写入独立 `run-*/receipt.json`。失败时从 `commands` 取宿主原始退出码、日志、工作目录和可复制命令。
