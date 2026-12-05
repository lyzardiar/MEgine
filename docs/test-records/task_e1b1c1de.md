# task_e1b1c1de — Canvas SpriteSwap Overlay 真值审计

- 范围：`scripts/audit-canvas-sprite-swap-overlay.py`；历史候选 `c85ba26` 的 SS-02/03 Overlay 缺项，未重新构建或声称 SS-05 全项通过。
- 依据：`scripts/verify-canvas-sprite-swap.py` 的夹具、回放步与 ROI，脚本中的逐步槽位和显隐、切片颜色与遮罩，以及 `crates/me-gpu/src/ordered_quad.wgsl` 的 sRGB 解码及直通 alpha 混合。禁用勾选图采用默认 tint (0.55, 0.55, 0.58, 0.65)，在 slice 15 上线性混合后编码为 RGBA (136,191,194,255)，不从截图取真值。审计逐组记录步、控件、ROI、预期和来源；缺少独立真值单独失败。
- 输入 `G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/release-audit.json` SHA-256 `726bc72d15004333af484689ce885c0c8e7de2596766cf07240206b1b0716e60`。对应帧为同目录 `sprite-swap-matrix/`。
- 命令：`python scripts/audit-canvas-sprite-swap-overlay.py G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/sprite-swap-matrix G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/release-audit.json --output tmp/docs-artifacts/task_e1b1c1de/overlay-audit.json`。退出 1；207/207 缺项有真值，688 次双端比较；两步禁用勾选图双端均零差异；唯一失败 `matrix/keyboard/Toggle/player` 48 像素、最大通道差 127，回放 `KeyDown(Space)`，保留真实失败。
- 定向篡改检查：复制所需帧及报告，在 Editor initial Button ROI 改 1 像素，审计退出 1 且报告该像素；删除缺项列表一组后退出 1 且报告缺项列表不一致。探针断言整体退出 0；报告保存在 `tmp/docs-artifacts/task_e1b1c1de/probe/`。`git diff --check` 退出 0。
- 结果报告 SHA-256 `6f76e42406c1851a49ee9bd2f29caa5c7432d5e8c515e2115bf81ca7c6e2de10`。风险及待修：Space Player 样本失败，需修复后在相应候选重跑；本次未执行新的双端构建或运行。
