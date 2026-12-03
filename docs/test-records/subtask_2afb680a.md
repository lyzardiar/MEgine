# subtask_2afb680a：QuickJS 执行优先级 QA

候选 `5651798143d9ef62e83795e64fdd50f03a7d99d6`，`G:/work/github/MEgine/tmp/shared-release-candidates/5651798/candidate.json`：Windows x86_64 Release；Editor SHA-256 `0b86027bafea88cbbe0538a49fbabf89d12223e9ef78aae61d4e2268e22d5c7d`，Player `292098bfe9d068a2918c16adf1ed1f365e089b0c8290ca748fa16d080f000d03`，CLI `0fa4a821444aa2562a7ce2672d37b5e128ad986932e399ec1f677164a3af3215`。未修改业务代码。以下根目录简称 E：`G:/work/github/MEgine/tmp/docs-artifacts/script-execution-priority/task_3bb5a493`，R：`E/editor-staged/run-75e615dafb7ba436fa95767cadbb0f27`，O：`E/subtask_2afb680a`。

原 Editor 探针退出 101：`E/editor.log` 中 schema 47 不符合探针期望 48，断言位置 `crates/me-editor/src/headless_script_execution_priority.rs:65`。只调整版本标记的隔离 staged 夹具运行退出 0，`E/editor-staged.log`、`E/editor-staged.exit`、`R/editor.jsonl`。200 px 原帧：`R/inspector-200-edit.png`、`R/inspector-200-error.png`、`R/inspector-200-play.png`。

## 执行与逐回调对账

- 冻结 Player 命令：`me-player.exe --nographics --project <R/cooked-rev1|R/cooked-rev2|R/author> --script-execution-priority-report <O/probe-对应名称>`，三次退出 0。各报告 `player.jsonl` 含每条回调的帧、固定步、序号、稳定实体 ID、槽 ID、修订及退役状态。Rev1 与 Editor 对应 72 个检查点逐项比较 hook、label、revision、retired、entity_stable_id、slot_id、fixed_step、during_fixed_step：72/72 一致。Rev2 66/66 在排除修订后相同；实际 A/C 修订 2，B/D/E 修订 1。两个独立会话均包含在报告。SP-04 作者产物两轮依次 `Awake/Enable A B C D`，`Start/Fixed A C B D`、`Update A C B D`、Batch。
- 生产 Windows 包：`crew-build -- <冻结 me-cli.exe> build <R/cooked-rev1|R/cooked-rev2> --target windows --out <O/build-对应名称>`，两包构建成功；日志 `O/build-cooked-rev1.log`、`O/build-cooked-rev2.log`。冻结 Player 同上述命令改用生产包路径，Rev1、Rev2 均退出 1；`O/production-cooked-rev1.log`、`O/production-cooked-rev2.log`。生产包只含启动 Main，探针 `crates/me-editor/src/script_priority_replay.rs:107` 无条件读取 Legacy.mscene.bin 报文件不存在。不能将探针工程通过解释为生产 Cook 通过。将该文件仅加入独立副本 `O/diagnostic-cooked-rev1`、`O/diagnostic-cooked-rev2` 后，Player 均退出 0，报告 `O/diagnostic-report-*`；这不是原生产包。
- 源夹具 Main RON SHA-256 `1e67f65138c5f8b75ca4578152d5c420825742d4fffac3e3b03a5bea7ea5883d`；Rev1 Main 二进制及两个生产包 Main SHA-256 `247507c6a66b13a002bdc1c705030d4692e37146f823807678df2829e4046a8a`；Rev1 Shared.js `7d4bd2ee1b000142d7c3b8fbc69e842899d02f6d5d603ec0b6d822c26416e7e5`；Rev2 Shared.js `1e137351f7873883e5be409970d9ebaf6ff66986af6689c30f63a2ddd9944238`。
- 旧档证据限制：`R/cooked-rev1/.../Legacy.mscene.bin` SHA-256 `8712ac9330b308541bc2674b523aecc04eff408776f0083ee3ecaef620679728`，实测魔数 MSCENE48；由 `headless_script_execution_priority.rs:63`–`:72` 从缺字段旧 RON 用当前写入器生成，并非真实旧二进制。仓库真实历史样本 `crates/me-scene/tests/fixtures/legacy-v8.bin`（MSCENE08，SHA-256 `dc946bd154e3791e0ddca167eee4e8616f125bdab272c26b9189f7245e7c6ac5`）及 `crates/me-scene/src/format/fixtures/image_alpha_hit_v45.bin`（MSCENE45，SHA-256 `e6261e151d71dabbc6e28958850835038424025ad2291211f2d4d6b5719cfdf1`）已核实魔数和来源，尚未在本夹具中验证真实旧档槽及双端回调。

## 判定

- SP-01：隔离探针双端两轮共同序列通过；原生产包探针失败，生产双端验收未通过。
- SP-02：等值、边界、换序、重复层级键及缺字段 RON 的探针通过；真实早期和 MSCENE45 旧二进制及生产包未通过验收。
- SP-03：隔离探针双端两轮禁用、重启用、Stop 通过；生产包验收未通过。
- SP-04：Editor 作者事务和三帧已取证，作者探针两轮改序通过；正式生产包改序验收见后续补充。
- SP-05：Editor 隔离探针覆盖成功、语法失败、初始化失败、暂停恢复及 pending Stop 两轮；Player 探针 Rev1/Rev2 顺序通过；正式生产包验收未通过。

实际命令输出及原始报告在 E，不纳入 Git。需修复探针和生产包布局契约，补真实旧魔数夹具及逐回调验收后重测；现有通过证据仅限上述范围。

补充：`crew-build -- <冻结 me-cli.exe> build <R/author> --target windows --out <O/build-author>` 退出 0，日志 `O/build-author-retry.log`；冻结 Player 对 `O/build-author` 的同一无头探针退出 1，`O/production-author.log` 为同一缺失 Legacy 文件错误。改序生产 Main SHA-256 `3082409266fcb51763614a128dcaac115c2faa293fcf9bc1c60d03b3ed123fc7`。三个生产包 `build-manifest.ron` SHA-256：Rev1 `00a80bee2f13fb43b599b7b533e59f2096adb5c105de193387378042b354d6f2`、Rev2 `13aac6513c922a94e97f8f1df9c702cc90a3e4e9e413710f3d58e217500ee08e`、作者 `6e8af81d6484718401f18b98b2deaac4e48c3e5850959944a686f801d790a789`。SP-04 正式生产包验收失败。
