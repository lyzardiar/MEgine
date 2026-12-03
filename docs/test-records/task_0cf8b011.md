# task_0cf8b011 动画事件 WebGPU 复验

- 当前工作树 `d83427a404f3c5793690cfb65ce265bafaf575e9`；核查主干 `60878c0f4a02e7431a7f3f667a2c9b20093a8d20`。相对候选 `85f2becf4fa6c7540b4fc38f87a885cf6e98ebe9`，本工作树生产 crates 差异仅为 Editor 无头事件探针，Cargo.lock 一致；此结果不能代表全部主干代码。
- 冻结候选 `G:/work/github/MEgine/tmp/shared-release-candidates/85f2bec/candidate.json`；CLI SHA-256 `faee1cd9c42ab4602c2c8d8352b9eb4fbc9674a4adaab24e60cefbc921cd6b7c`；Cargo.lock SHA-256 `e0ca98fa1bea82013e0c2b907b9ed0eb54c242034be7c8f99fed2de114d95f25`。
- 工具 `G:/work/github/MEgine/target/wasm32-unknown-unknown/tools/wasm-bindgen-0.2.130/wasm-bindgen.exe --version` 退出 0，输出 `wasm-bindgen 0.2.130`；SHA-256 `7260ba9be5cc80e09d72a61160bc52849327c3fb54b64b5ecddf4cf9fb522b38`。
- 原失败保留于上游 `task_51e958a6` 工作树 `tmp/docs-artifacts/task_51e958a6-c2aff3a/webgpu/` 及其 `docs/test-records/task_51e958a6.md`：驱动退出 1，四个正例各退出 4，`WasmBindgenCliMissing: program not found`，六项负例通过；此为旧候选 `c2aff3a` 的结果。
- 本次命令：

```powershell
$env:ME_WASM_BINDGEN_BIN='G:/work/github/MEgine/target/wasm32-unknown-unknown/tools/wasm-bindgen-0.2.130/wasm-bindgen.exe'
crew-build -- python -B scripts/verify-webgpu-animation-events.py --cli G:/work/github/MEgine/tmp/shared-release-candidates/85f2bec/me-cli.exe --engine-root . --candidate d83427a404f3c5793690cfb65ce265bafaf575e9 --out G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/animation-clip-events/task_0cf8b011/retest
```

- 实测：受管队列持续排队，脚本未启动、无退出码及产物；已中止排队。四个正例 `forward`、`clip-invalid-event-tolerated`、`unbound-slot`、`scriptless-target` 与六个失败分支 `missing-clip`、`missing-controller`、`missing-controller-state-clip`、`missing-source-sprite`、`clip-invalid-header`、`clip-invalid-ron` 均未复验；浏览器运行未执行。需重跑以上命令并检查回执和产物指纹，再交 `task_51e958a6`。无业务源码修改。

## 返工复验（2026-12-03）

- 隔离工作树 `79f3e35c77b787e0a8cb16d88cc6ad3346f5f8e5`；主工作区 `rewrite/v2` 当时为 `cc619fe7bd3572fad849e4e63a2417063dedc8d1`。`git diff --quiet 79f3e35 cc619fe -- Cargo.lock crates scripts/verify-webgpu-animation-events.py` 退出 0。相对 `85f2bec` 的 crates 差异仅在 Editor 无头探针和 Player 物理报告，CLI 及其余 crates、锁文件一致。复用上述冻结 CLI，不重复构建。
- 实际命令与前节相同，但 `--candidate` 改为 `79f3e35c77b787e0a8cb16d88cc6ad3346f5f8e5`，`--out` 改为 `G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/animation-clip-events/task_0cf8b011/retest-79f3e35`。工具版本、CLI 与锁文件 SHA-256 均再次核对，与前节一致。
- 实际结果：队列提示等待前置编译释放锁，持续约 14 分钟未启动 Python；中止后进程退出 1，无本轮 receipt、导出产物或浏览器运行。四个正例和六个失败分支均未复验，不能判为通过。需在队列可用时重跑上述命令，逐项记录退出码、产物指纹及浏览器覆盖后交 task_51e958a6。
- 保留旧候选 `c2aff3a` 原始回执 `C:/Users/Administrator/AppData/Local/AgentCrewStudio/worktrees/MEgine-67ece4a582/task_51e958a6/tmp/docs-artifacts/task_51e958a6-c2aff3a/webgpu/receipt.json`，SHA-256 `ec3cdf0214730db8c2cea661f02570edddd7b7ae8f286dad5ae6252e2a31af36`；原驱动退出 1，四项正例退出 4（`WasmBindgenCliMissing: program not found`），六项失败分支通过。旧回执不代表本轮结果。
