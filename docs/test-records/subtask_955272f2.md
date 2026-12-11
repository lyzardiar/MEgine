# subtask_955272f2：RawImage 作者事务与归档验收

- 范围：`docs/designs/canvas-raw-image-round3.md` RI-07；冻结候选 `dd83e6e75e0274277c3a730a3c8a313e1b3085e7`，Release，`x86_64-pc-windows-msvc`。
- Editor：`G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-editor.exe`；SHA-256 `08986c30e53c4f49ce65c4787362134ec159f9525a4314838f4c02c6243e066c`，与 candidate.json 一致。
- 源工程：`G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/fixture/source`。原记录中的 `tmp/docs-artifacts/task_e1b0295a/source` 在本工作树和共享目录不存在；共享候选夹具的 full 场景含 Raw 节点和 RawImage。

## 执行结果

```powershell
& 'G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-editor.exe' --nographics --verify-canvas-raw-image-authoring 'G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/fixture/source' 'assets/scenes/full.mscene.ron' 'G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/authoring'
```

退出码 101。日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/authoring/run.log`，SHA-256 `bbbc818783c2486af75c3c65de2331933e335de2b17bfaeecac72288c6d60c0b`。Vulkan 设备初始化后，`crates/me-editor/src/headless_canvas/auto_layout.rs:142` panic：`missing UiTree node RawUvX`。`raw_image.rs:35` 通过 `authoring_input.rs:49` 定位控件时触发；不能仅凭此确定是控件本身缺失还是滚动后未生成。命令即最小复现。未生成 authoring.json、归档或截图。

- 通过：候选指纹与清单一致；场景文件含 RawImage 的纹理 GUID、UV、Tint 初值。
- 未完成：创建、绑定、UV、Tint、清除逐笔 Undo/Redo；取消和无效值零历史；文本及二进制保存重开；Prefab 源传播、键级还原和物化；Play/Stop 隔离。探针在所有事务断言前失败，不能将代码中存在的断言视为通过。
- 探针覆盖缺口：`crates/me-editor/src/headless_canvas/raw_image.rs:55` 清除只断言 Undo；`:106` 创建、`:112` 绑定没有各自 Undo/Redo 断言；`:146` Prefab 检查既有实例及 UV 还原，没有执行源修改传播或物化验证。修复阻断后仍需补充这些验收并逐值重跑。
- 风险：RI-07 整体未通过；需修复无头探针或控件生成问题，补足上述覆盖后对同一候选重验。无人工桌面操作要求。
