# subtask_60f93be6：脚本显式发射验收

## 候选与范围

冻结候选提交 `a5bea29fff5486ce564e518b7f486231d0fd7975`，Windows x86_64 Release，默认特性。清单：`G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/candidate.json`。实测 Editor SHA-256 `01e2e0860f45b170751340e6f7c003b5aaeef7fbaa0a21c424858bcc2512adb0`，Player SHA-256 `b4ab8577b91c117bfaa30cbec1fc0cfff92207f2c8d5d0d0aaefe58eba2cb564`，均匹配清单。测试源码工作树 HEAD `80997b2dd7c849342af1d43377448d720e0c2ca0`；`git diff --name-only a5bea29 -- crates/me-script crates/me-vfx scripts/verify-particles-2d-script-emit.py` 无输出，不代表其他依赖与候选完全相同。单元测试是工作树源码结果，不是冻结二进制运行结果。

## 实测

- `crew-build -- python scripts/verify-particles-2d-script-emit.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/me-player.exe`：退出 0；Editor、Player 各退出 0；PSE-02、PSE-05 fixed、PSE-05 random 均 0 差异。原始快照、日志和判定在 `tmp/docs-artifacts/particles-2d-script-emit-66rmwleg/`；`verdict.json` SHA-256 `d02b3ff97393e6417ea2f9bfc3107a1619ed78a6d2b2da8f58ade760736701c7`。
- `cargo test -q -p me-vfx --lib pse_`：退出 0，8 通过、0 失败。
- `cargo test -q -p me-script --lib pse`：退出 0，4 通过、0 失败。含真实 QuickJS 回调提交、异常回滚、热重载失败回滚和成功提交；GPU 测试使用替身。
- Web 既有回放首次运行 `crew-build -- powershell -NoProfile -File scripts/replay-particle-state-wasm.ps1 -Bindgen G:/work/github/MEgine/target/wasm32-unknown-unknown/tools/wasm-bindgen-0.2.130/wasm-bindgen.exe -Output tmp/docs-artifacts/subtask_60f93be6/web`：退出 1，PowerShell 执行策略拒绝运行。已核验 bindgen 版本 0.2.130，SHA-256 `7260ba9be5cc80e09d72a61160bc52849327c3fb54b64b5ecddf4cf9fb522b38`。

## 逐项判定

| 条目 | 结果与范围 |
|---|---|
| PSE-01 | 内核测试通过；真实 Web 回调未覆盖。 |
| PSE-02 | 冻结 Editor / Player 双端零步、多子步和回调逐步对账通过。Web 未覆盖。 |
| PSE-03 | 内核容量、回收及序号测试通过；Web 未覆盖。 |
| PSE-04 | 内核无请求与 Burst/速率顺序测试通过；Web 未覆盖。 |
| PSE-05 | 冻结双端固定和随机种子、重启及 Play 重进通过；内核通过；Web 未覆盖。 |
| PSE-06 | 内核禁用、父级失活、移除、销毁及句柄检查通过；Native 回调操作顺序通过；Web 未覆盖。 |
| PSE-07 | Native 参数校验和 GPU 路由替身测试通过；生产 GPU 到 CPU 实际回退没有直接证据，Web 未覆盖。 |
| PSE-08 | 内核手动发射、空闲及 trigger-only 测试通过；Web 未覆盖。 |
| PSE-09 | 内核全局容量与层级顺序测试通过；Web 未覆盖。 |
| PSE-10 | 内核和 Native 4096 请求上限、最大数值、抛错回滚与热重载事务通过；Web 未覆盖。 |

## 待修复与风险

`crates/me-script/tests/particle_state_wasm.rs:14` 的现有 Web 回放只调用粒子状态回放，`crates/me-script/src/particle_state_tests.rs` 无 `emitParticles2D` 调用；因此现有入口不能验证真实 Web 显式发射提交或抛错回滚。应补充 Web 脚本回调探针并运行锁定 bindgen 后复验。`crates/me-script/src/particle_emit_tests.rs:12` 的 GPU 为路由替身，`crates/me-script/src/particle_emit_tests.rs:34` 的 fallback 是直接配置的 CPU 粒子系统，不能证明生产环境实际回退。完整验收不通过。

Web 重试：`crew-build -- powershell -NoProfile -ExecutionPolicy Bypass -File scripts/replay-particle-state-wasm.ps1 -Bindgen G:/work/github/MEgine/target/wasm32-unknown-unknown/tools/wasm-bindgen-0.2.130/wasm-bindgen.exe -Output tmp/docs-artifacts/subtask_60f93be6/web` 退出 1。WASM 编译及 bindgen 均退出 0；`scripts/replay-particle-state-wasm.ps1:29` 的 `node -e` 参数在 Windows PowerShell 中丢失 JavaScript 字符串引号，Node 报 `SyntaxError: missing ) after argument list`。以同一生成产物运行 `node tmp/docs-artifacts/subtask_60f93be6/web/run-replay.cjs tmp/docs-artifacts/subtask_60f93be6/web/wasm-node/particle_state_wasm.js` 退出 0，输出 `Web WASM PST replay passed`。该回放验证粒子状态，不覆盖显式发射。
