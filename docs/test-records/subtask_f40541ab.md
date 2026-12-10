# subtask_f40541ab：OP2 双端对账

- 候选提交 `5edbd10ec7f53c02a73b238e4092c25b195351d8`，源码树 `7cf1f67a5f40595cd7446c616733fd693e261cb4`；Windows x86_64 MSVC，Release，默认特性。复用冻结 Editor 和 `cooked-op2`。候选目录 `G:/work/github/MEgine/tmp/shared-release-candidates/5edbd10/`；`candidate.json` SHA-256 `52e3ef3d239750a1b13d0beebf6985e33821558560fc0399eee3b776d08423b8`，`cooked-op2.json` SHA-256 `d12efd77ecba566ee5f384575136beaf6fa44071db49ea7ac8b131dd4c9ddccb`。回放脚本校验候选可执行文件和 Cook 包各文件哈希。
- 仓库根目录命令：`pwsh -NoProfile -File G:/work/github/MEgine/tmp/docs-artifacts/task_b0300635/integrated-5edbd10/replay.ps1 -Candidate G:/work/github/MEgine/tmp/shared-release-candidates/5edbd10 -Case op2 -Phase replay`。总退出码 0；Editor Play 0，Cooked Player 0，独立真值校验器 0。两端各 74 条，失败 0；按规格核对字段、顺序、稳定 ID、双入口与冻结标记，两端结果一致。
- OP2-09 七条全部通过：同步前旧位置仍命中 Q、新位置为空；同步后旧位置为空、新位置命中 Q；替换后排除旧句柄仍命中 Q2；固定步 1 命中 Q2。每条查询状态不变，双端结果及句柄冻结。逐条结果见下方 `per-sample.tsv`。
- 原生宿主与热重载证据引用 `docs/test-records/task_b0300635.md`：OP2-09 修复 `f7d3b22` 的原生宿主测试 1 通过、退出 0；该记录后续集成原生复验登记 `me-scene` 包含 OP2 原生宿主 74 条通过，`me-script` 热重载通过。早期 OP2-09 宿主失败和修复前记录亦保留在该文件中。本次没有重跑原生测试。
- 证据目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_b0300635/integrated-5edbd10/op2/`：
  - `editor/overlap-point-2d.json` SHA-256 `757242038ff111f1a411ae6e93757a03d6da63f4c974339fcd85a9d1580a6c6c`
  - `player/overlap-point-2d.json` SHA-256 `0fdf1ddbe85e8b3c3448dc879482325f724f8b18912efca90e1fc345e40901cf`
  - `per-sample.tsv` SHA-256 `bcb20435de3c5353a27caac0b1e68aa9a9cd526d34249e5513daf6dda41331e0`；由 `per-sample.py` 从独立 oracle 与两端回执生成，输出 `rows=74 editor_fail=0 player_fail=0`，退出 0。
  - `compare.log` SHA-256 `5dd940f6e8bae29a953dd2324b2f150fa927e160caaef374ff63896b91c7cff0`；`commands.jsonl` SHA-256 `429d8867ce40aea0a6e6bd76b24c043d62278a012263001369eac1210d132802`；另有 `editor.log`、`player.log`。
- 待测项：本单范围内无。风险：原生宿主及热重载沿用上述既有记录，未在本次回放重复执行。
