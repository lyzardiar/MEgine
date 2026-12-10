# OCP 双端回放验收

候选：`5edbd10ec7f53c02a73b238e4092c25b195351d8`，Windows x86_64 MSVC Release，default features。复用冻结 Editor 与 cooked-ocp。

命令（仓库根目录）：
`pwsh -NoProfile -File G:/work/github/MEgine/tmp/docs-artifacts/task_b0300635/integrated-5edbd10/replay.ps1 -Candidate G:/work/github/MEgine/tmp/shared-release-candidates/5edbd10 -Case ocp -Phase replay`

实际结果：总退出码 0；Editor 0；Player 0；报告哈希比较及样本数检查通过。两端各 42 条（34、4、4），errors 均为空，失败对象无。对照 `docs/designs/physics-2d-capsule-overlap.md` 第 4 节，OCP-01～07 的报告命中集合、顺序、传感器标记、chunk 去重与登记顺序、同步发布名称序列均符合预期。两端报告 SHA-256 均为 `453257A192FE0FC96D9B51C8D067B91076F7F00D8AD98479214645BAFE3702A1`。

证据目录：`G:/work/github/MEgine/tmp/docs-artifacts/task_b0300635/integrated-5edbd10/ocp/`，包含 `editor/capsule-overlap-2d.json`、`player/capsule-overlap-2d.json`、`editor.log`、`player.log`、`commands.jsonl`、`compare.log`。候选登记：`G:/work/github/MEgine/tmp/shared-release-candidates/5edbd10/candidate.json`。

证据限制：报告仅输出实体名称、传感器标记和槽位，未输出完整实体 ID、查询前后位姿、碰撞体数量及事件队列；因此不能仅凭本次回执证明 OCP-06 完整 ID 或 OCP-01/OCP-07 状态不变。以上检查未执行，不计入通过项。未发现样本命中差异。
