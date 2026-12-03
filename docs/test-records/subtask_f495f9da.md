# subtask_f495f9da：AF-04 旧 RON 固定步对照

范围：`assets/physics-2d-mvp/scenes/Main.mscene.ron`、对应历史 MSCENE49 与候选 a0bd5b8。未改功能代码。完整命令、指纹、复用证据与局限见主工作区 `tmp/docs-artifacts/subtask_f495f9da/report.md`。

- 已核验 RON SHA-256 `2f7abf5aea146189f57a6b0416739ccebe1117d4c53c3af9be442d714490981d`，归档 `1cb682a99385a5fc9241a83b678b05b8ded31d1fd584d00f4f96b5ef002324fe`，与历史 Cook 记录一致。
- 复用旧归档 Player 基线和候选对账：360 步、1820 刚体采样、12 条 Trigger 一致，命令及审计退出 0；旧 RON 只读与 Play/Stop 输入指纹检查通过。上述结果不直接证明 RON 固定步轨迹。
- 待补：`cargo test -q -p me-scene area_force_v49_and_legacy_ron_decode_without_component -- --nocapture`。本次在受管构建队列等待超过 6 分钟未进入执行，手动中止退出 1，0 样本、首差异未知。桥接仅对稳定 ID 4 的位置、角度、线速度及 Trigger 对照 60 步，不涵盖全部刚体与角速度。需按结果判定剩余覆盖风险。
