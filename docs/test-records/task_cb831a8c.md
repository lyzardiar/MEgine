# task_cb831a8c · 2D 相对关节与粒子环形缓冲共享 Release 验收

## 集成范围

- 本单独立记录 `docs/test-records/task_cb831a8c.md`。验收源码为主干 `a5bea29fff5486ce564e518b7f486231d0fd7975`，Git 树 `7bc538235268d97a35a776ee27b3425b6cca003f`，Cargo.lock SHA-256 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。
- 四项前置 `adea179`、`8352b6d`、`458811d`、`d8d7e2c` 均为 `94ebec8` 祖先。`94ebec8..aaf6eef` 合入 Canvas 验收记录与 CT2 集成测试夹具。`aaf6eef..a5bea29` 增加 Canvas 运行时回放入口，快进发生在 Editor 作者测试与 Release 编译前。粒子模拟、归档、资产、锁文件和本单回放脚本保持同一输入。18 份既有清单的构建输入至少有一项不匹配。
- 覆盖规格 `docs/designs/relative-joint-2d.md` §5、`docs/designs/relative-joint-2d-ue.md` §6、`docs/designs/particle-ring-buffer-2d.md` §5、`docs/designs/particle-ring-buffer-2d-ue.md` §4、`docs/designs/particles-2d-script-emit.md` §5。

共享证据目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_cb831a8c/`。以下日志路径以此为基准。

## 定向检查

| 命令或入口 | 退出码 | 通过 | 失败 | 未执行 | 结果及证据 |
| --- | ---: | ---: | ---: | ---: | --- |
| `cargo test -q -p me-vfx --lib simulation::tests::ring_buffer::prb_` | 0 | 7 | 0 | 0 | PRB-01～08、10。PRB-08 的零步帧不消费请求，F1 按 Burst／Rate／Explicit 产生 ID 0／1／2，替换 `0→1、1→2`。`94ebec8/prb-vfx.log`。 |
| `crew-build -- pwsh -NoProfile -NonInteractive -File <证据目录>/run-extreme.ps1` | 0 | 1 | 0 | 0 | 内部执行 `cargo test -q --locked -p me-vfx --test prb_qa_extreme -- --nocapture`。16 次容量准入，实际出生 `2,5,6,8,12,14`，替换 `2→6、5→8、6→12、8→14`。末步存量 `12:1、14:1`。`fc5dba9/prb-extreme.log`。 |
| `cargo test -q -p me-scene --lib prb_` | 101 | 0 | 0 | 3 | 测试目标编译失败。首错 E0432，`crates/me-scene/src/format/drag_drop_tests.rs:1` 导入 `super::upgrade_scene`，随后有四处 E0425。`crates/me-scene/src/format.rs:112` 在 `d5f817a` 改用带诊断的升级入口。`94ebec8/prb-archive.log`。 |
| `crew-build -- pwsh -NoProfile -NonInteractive -File <证据目录>/run-archive.ps1` | 0 | 3 | 0 | 0 | 以公开加载 API 执行原 PRB-09 与 PRB-UE-09 断言。缺字段 RON／Prefab、v69／v17 BIN、显式禁用五组均匹配 F0～F7。三模式往返、Prefab 覆盖展开、非法区间拒绝及修复通过。`aaf6eef/prb-archive-public.log` 及 `aaf6eef/prb_qa_archive.rs`。 |
| `cargo test -q -p me-editor particle_ring_buffer_` | 0 | 3 | 0 | 0 | 360／200 px 布局与键盘、循环区间事务与 Undo／Redo、Scene 预览与工具栏恢复。`94ebec8/prb-author.log`。 |
| `python scripts/verify-particles-2d-script-emit.py --self-test` | 0 | 1 | 0 | 0 | 20 个 PCG 真值匹配，7 组变异回执均被拒绝。`fc5dba9/pse-oracle.log`。 |
| `python scripts/verify-relative-joint-2d.py --stage-only --out tmp/docs-artifacts/task_cb831a8c/94ebec8/rj-fixture-smoke` | 0 | 1 | 0 | 0 | 成功校验并布置冻结 RON 和 MSCENE69 夹具。此行产物在本任务工作树的 `tmp/` 下。 |

`crates/me-scene/tests/fixtures/particle-ring-buffer-v69.bin` SHA-256 为 `2aae1a44d5ea98541e90a1b39d446bb9080291238fc185cff77b4a1b7cda5fcf`，与任务 `task_4d014f2d` 回执一致。

## 冻结候选

`crew-build -- pwsh -NoProfile -NonInteractive -File <证据目录>/freeze-release.ps1` 内调用 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`。受管队列使用共享 `target/`，Windows MSVC x64，Release 默认特性。Cargo 退出 0，耗时 13 分 17 秒。

候选目录 `G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/`。复核工作树提交、Git 树、锁文件及三个文件的 SHA-256 均与清单一致。

| 文件 | SHA-256 |
| --- | --- |
| `me-editor.exe` | `01e2e0860f45b170751340e6f7c003b5aaeef7fbaa0a21c424858bcc2512adb0` |
| `me-player.exe` | `b4ab8577b91c117bfaa30cbec1fc0cfff92207f2c8d5d0d0aaefe58eba2cb564` |
| `me-cli.exe` | `b189533e44d4994007c33a4ae97e48e8b6ecae8cf5064d241f86a451f92f1729` |
| `candidate.json` | `b294d5ef0be8c529e08256fa9e14b2561321d6807d7bee1c79ac2dff74bb317a` |
| `a5bea29/release.log` | `134138a6f8fafdb209d419daa537242056951224b794c8fb398cbaca286011cc` |
