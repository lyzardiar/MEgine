# task_96a18fb4 SpriteShape2D 夹具与对拍驱动

- 基线：406a21d64afc9e0463349f92b4c859afe94a4c15。
- 变更：`assets/sprite-shape-2d/` 五项资产及固定 GUID sidecar；`scripts/generate-sprite-shape-2d-textures.py`；`scripts/verify-sprite-shape-2d.py`。
- `python scripts/verify-sprite-shape-2d.py --static`：退出码 0，五项资产哈希和 sidecar 检查通过。
- `npm run check:asset-meta`：退出码 0，missing=0、errors=0；该命令报告 Frostbound 资产 95 项，并执行暂存资产配对检查。
- 合成 640x360 帧按规格写入 26 个探针，九帧和自检报告通过对拍；单个非探针像素注入 RGB 差值 3，门禁按预期拒绝（MAE=0.0000043402778，MaxDiff=3）。合成测试非真实渲染验收。
- 待批次验证：`python scripts/verify-sprite-shape-2d.py --bin-dir <冻结二进制目录> --evidence-dir tmp/docs-artifacts/<新目录>`；当前基线未发现 `--verify-sprite-shape-2d` Editor 入口，也未提供冻结候选，真实渲染、图集重烘焙和缺页回退未执行。依赖上游实现无头契约并报告 SourceFallback。
- 风险：场景为规格原文，尚未在实现完成的 Editor/Player 上验证解析及渲染；图集移动和缓存命中由上游自检报告证明。
- 临时产物：`tmp/docs-artifacts/`；本次合成测试临时目录已自动清理。

- 返工：`scripts/verify-sprite-shape-2d.py` 将 `P_s1_pad8` 与 `P_s1_fallback` 独立检查为 MAE_RGB=0、MaxChannelDiff=0（含 Alpha）；图集重烘焙保持 MAE_RGB=0、MaxChannelDiff<=1。
- `python scripts/test-verify-sprite-shape-2d.py`：合成帧完全相同，MAE_RGB=0、MaxChannelDiff=0，退出码 0。
- `python scripts/test-verify-sprite-shape-2d.py --fallback-alpha-delta 1`：仅缺页回退帧 (0,0) 的 Alpha 加 1，报告 `SourceFallback drift: MAE=0.0, MaxDiff=1`，退出码 1（预期拒绝）。脚本临时帧保存在 `tmp/docs-artifacts/` 下并自动清理。
- 真实双端无头渲染由 task_5cab516b 在验证入口合入后执行；上述结果为合成帧门禁测试。
