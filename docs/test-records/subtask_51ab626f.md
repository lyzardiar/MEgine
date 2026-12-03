# subtask_51ab626f：矩形 Tilemap 候选回归

- 指定候选：`7355b4abb6f7e4d48caa8962a43c1716474f33a6`；目标配置：Windows x86_64 Release，Editor / Player / CLI，无头。
- 工作树 HEAD：`7cb37e11d307d47297a050e08a30ea4f959be09b`；已跟踪文件干净。候选清单 `tmp/shared-release-candidates/7355b4a/candidate.json` 声明指定提交及 build ID，SHA-256 `91eabd02d2cf4da1d320cfef3a9b54b39e52e6b837016db3f707042f23577a6b`。本次门禁在二进制校验前退出，不能声称已实测二进制指纹或 Build ID。
- 命令（本任务工作树）：

```powershell
crew-build -- python scripts/verify-tilemap.py --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/7355b4a --candidate 7355b4abb6f7e4d48caa8962a43c1716474f33a6 --build-number 7355b4abb6f7e4d48caa8962a43c1716474f33a6 --evidence-root G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/tilemap-grid/task_a866d6c9/7355b4a
```

- 退出码 1：`setup FAIL checkout HEAD differs from --candidate 7355b4abb6f7e4d48caa8962a43c1716474f33a6`。定位 `scripts/verify-tilemap.py:384`、`:387`。这是候选检出不一致的门禁失败，非矩形功能用例失败；复现命令如上。
- 26 项实际结果：通过 0、失败 0、未执行 26；定向 Cargo 测试与候选二进制运行均未触发。上游静态夹具核对不计入本次结果。
- 报告：主工作区 `tmp/docs-artifacts/testing-batches/tilemap-grid/task_a866d6c9/7355b4a/acceptance-498e0ae9b29d4f81a3d1e937fe69e11b/summary.json`；SHA-256 `5f2f8c6c8dee65d2c2b009272b0c315ac5a35fc32f558bc53f53a531fa237416`。
- 待修复：平台提供 HEAD 为指定候选的干净托管检出后，在该检出重跑上述命令；不可绕过版本门禁或把其他源码上的 Cargo 测试算作候选验证。
