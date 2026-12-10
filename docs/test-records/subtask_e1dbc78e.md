# CD2 双端距离与快照回放

- 候选：`5edbd10ec7f53c02a73b238e4092c25b195351d8`，`x86_64-pc-windows-msvc`，Release，默认特性；复用冻结 Editor 和 `cooked-cd2`。
- 命令（仓库根目录）：`pwsh -NoProfile -File G:/work/github/MEgine/tmp/docs-artifacts/task_b0300635/integrated-5edbd10/replay.ps1 -Candidate G:/work/github/MEgine/tmp/shared-release-candidates/5edbd10 -Case cd2 -Phase replay`。总退出码 0，Editor 0，Player 0。
- 两端各 34 条距离相关观测，按帧为 27、3、4；含 31 条距离查询和 3 条引用未签发观测。两端 errors 均为空；逐项数值断言通过，容差 1e-5，包含有效性、重叠、有符号距离、见证点、法线、A/B 交换、销毁发布及重建、固定步和自查询；既有重叠查询回归也通过。报告记录世界坐标，夹具对设计真值作了平移。
- 逐对结果：`G:/work/github/MEgine/tmp/docs-artifacts/task_b0300635/integrated-5edbd10/cd2/editor/capsule-overlap-2d.json` 和 `G:/work/github/MEgine/tmp/docs-artifacts/task_b0300635/integrated-5edbd10/cd2/player/capsule-overlap-2d.json`。两份 SHA-256 均为 `ef00288d7a71b7fe32813d17f18cf08515e82e33828d9fad18a9817495ae98e0`。命令记录、日志及比较结果在同一 `cd2/` 下。
- 补充证据：提交 `200c324227b3927090b5bcf3224910332b74c038` 的原生测试，45 通过、0 失败、退出 0；其中物理 40 项、脚本 2 项、场景 3 项。CD2 47 对，35 有效、12 无效。销毁未同步保持距离 2、同步后旧引用无效、重建新引用距离 3；固定步后及零步均为 3；跨世界和旧会话无效；查询前后快照和既有重叠回归通过。该证据不是 5edbd10 双端结果。
- 原生日志：`G:/work/github/MEgine/tmp/docs-artifacts/task_b0300635/integrated-200c324/native-integration.log`，SHA-256 `011c9e2653f5b6397fa4158eba43399f4fc89fea0c23e76f0c7b6126d7e41348`；命令及详细范围见 `docs/test-records/task_b0300635.md`。
- 失败用例：无。未执行项：无；补充场景采用指定的先前原生证据。未修改产品代码。
