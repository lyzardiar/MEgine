# subtask_f495f9da：AF-04 旧 RON 固定步对照

范围：`assets/physics-2d-mvp/scenes/Main.mscene.ron`、对应历史 MSCENE49 与候选 a0bd5b8。未改功能代码。完整命令、指纹和覆盖边界见主工作区 `tmp/docs-artifacts/subtask_f495f9da/report.md`。

- 已核验 RON SHA-256 `2f7abf5aea146189f57a6b0416739ccebe1117d4c53c3af9be442d714490981d`，归档 `1cb682a99385a5fc9241a83b678b05b8ded31d1fd584d00f4f96b5ef002324fe`，与历史 Cook 记录一致。
- 复用旧归档 Player 基线和候选对账：360 步、1820 刚体采样、12 条 Trigger 一致，命令及审计退出 0；首个差异无。旧 RON 只读与 Play/Stop 输入指纹检查通过。
- 重跑 `cargo test -q -p me-scene area_force_v49_and_legacy_ron_decode_without_component -- --nocapture`，退出 0，目标测试 1 通过、0 失败。旧 RON 与由其生成的 v49 各 60 步、各 60 个稳定 ID 4 的位置、角度、线速度和逐步 Trigger 相等，首个差异无；测试断言 Trigger 非空，但未输出事件数量。
- 覆盖边界：桥接在当前 me-scene 测试环境运行，只比较 ID 4 且不比较角速度；生成的 v49 未声明字节等同历史 Cook 归档。360 步跨版本 Player 对账直接覆盖历史 Cook 归档，并非两版 Player 直接运行 RON。
