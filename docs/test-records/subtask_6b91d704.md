# subtask_6b91d704 · Canvas EventTrigger ET-05 验收

候选提交 `70fbfe14c7843c6b40b164e9ad3d67abab5c8303`，配置 Release、x86_64-pc-windows-msvc、default features；复用 `G:/work/github/MEgine/tmp/shared-release-candidates/70fbfe1/candidate.json` 和父任务既有 Cook 包。仅新增本记录，未更改产品代码。

命令（托管工作树）：`python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/verify-candidate.py replay ET-05`，退出码 0。七个子例均为输入、Editor 和 Player 运行、逐端独立真值及共享顺序对账退出码 0，首个差异：无。详细命令、日志及各报告 SHA-256 位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/cases/<case>/commands.jsonl` 和 `result.json`。

| 子例 ET-05- | 跳过或回调结果 | 双端事件报告 SHA-256（两端一致） |
|---|---|---|
| slot-deleted | SlotMissing | f75e9db5327f6979fe281e4bc62fe740f27fdedab24c59a590c9bb7a133ddbbd |
| slot-disabled | SlotDisabled | 73b1c62657c4f65914df8278adf81b6f3b92a74edf0fd7e9499824b11dd7adfd |
| method-missing | MethodMissing | 00b0431e2880345f8215416913aa322535fe7c00dc374ea2024073e2eb019a63 |
| slot-faulted | SlotFaulted | 8508bf495aa344382895228c17f18a7cce9f32f99432356ddbd4b2bd8c2140ac |
| target-deleted | TargetMissing | e5f28c23c138791f3636d9d194468cb856e644a7b14ff426bd31c7d48ad4455b |
| valid | S1 → S2 → S3 成功 | 68d28da79afbe6622ef609062c90d915f5270ac070faa48253a0005bb2e5eaab |
| throw | S2 CallbackFailed，S3 随后成功 | b42a9ec6a920c9330e915b08793fea5f5578077fba536c162f81dbd8f1c8da61 |

五种失效例均两次点击，S1、S3 每次成功，S2 按原因跳过；各端同原因诊断各 1 条。抛错例 S2 尝试一次、无成功记录，S3 继续执行。全部结果以逐端报告及独立预期为准。待测项：本子任务范围内无；其他 ET 用例由相应任务负责。风险：本次未重建候选或重新 Cook，依赖父任务冻结和 Cook 的正确性。
