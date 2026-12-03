# task_e9ef1e47 · QuickJS 脚本槽执行优先级

规格见 `docs/designs/script-slot-execution-priority.md` §1–5。合入 `rewrite/v2` 后，带执行优先级的场景写入 `MSCENE46`，主线 `MSCENE45` 及更早的槽档案各自使用冻结布局。零值按原层级、运行实体键和槽向量下标打破并列，固定步和帧更新在各自同步后冻结派发表。Prefab 记录区分继承槽的整槽覆盖与本地新增槽，保留既有新增槽冲突分配和恢复入口。

## 变更路径

- `crates/me-script/src/model.rs`、`lifecycle.rs`、`lifecycle/reload.rs` 和 `lifecycle_tests.rs`。槽元数据、双阶段快照、只读取证和阶段边界探针。
- `crates/me-scene/src/format*`、`prefab_diff.rs` 和 `prefab_diff/`。新归档、旧布局迁移、整槽覆盖和 Variant 往返。
- `crates/me-editor/src/inspector_script*.rs`、`script_ui_state.rs`、`headless_script_execution_priority.rs`、`headless_script_execution_priority/authoring.rs` 和 `script_priority_replay.rs`。Inspector 编辑、共享回放、事务及离屏证据。
- `crates/me-player/src/script_execution_priority.rs` 和 `assets/script-execution-priority/`。原生 Player 入口与 Rev1 作者夹具，含脚本和场景 sidecar。

## 单包与提交检查

| 命令 | 结果 |
| --- | --- |
| `cargo check -p me-scene --message-format=short` | 退出 0 |
| `cargo build -q -p me-player --bin me-player` | 退出 0，复用共享 Debug 缓存 |
| `cargo test -q -p me-script --lib script_priority` | 退出 0，1 通过。固定步当前派发保持原顺序，下一阶段采用回调中经宿主写入的新优先级，三个实例的代号保持 0 |
| `cargo test -q -p me-scene --lib script_priority_migrates` | 两项迁移通过，已由 `script_priority` 的定向运行实际执行 |
| `cargo test -q -p me-scene --lib script_priority_prefab` | 退出 0，单根夹具下 1 通过。覆盖继承、整槽覆盖、Variant、旧 RON 缺字段、RON/二进制重开、上游刷新和恢复 |
| `npm run check:asset-meta` | 退出 0，检查 75 个资产，缺失、未跟踪及错误各 0 |
| `python scripts/check-arch.py` | 退出 0，25 个 crate，34 个文件长度提示 |
| `git diff --cached --check` | 退出 0 |
| 夹具 JavaScript `node --input-type=module --check` | 退出 0，4 个脚本均通过 |

对照基线 `191ef35` 的归档定义，`MSCENE44` 冻结记录的 70 个实体字段、5 个旧槽字段及 rkyv 属性逐项匹配。旧二进制覆盖由迁移单测完成，双端回放同时覆盖旧 RON 和它的重新 Cook 成品。

## 无头复现

在仓库根目录运行，Editor 会将作者夹具复制到独立运行目录，以生产场景编码器生成 `cooked-rev1` 和 `cooked-rev2`。Player 读取该目录中的场景二进制及对应源码。直接把下列 `<运行目录>` 替换为 Editor 输出的 `run-*` 路径。

```powershell
cargo run -q -p me-editor -- --nographics --verify-script-execution-priority tmp/docs-artifacts/script-execution-priority/task_e9ef1e47 --capture-script-execution-priority
cargo run -q -p me-player -- --nographics --project "<运行目录>/cooked-rev1" --script-execution-priority-report "<运行目录>/player-rev1"
cargo run -q -p me-player -- --nographics --project "<运行目录>/cooked-rev2" --script-execution-priority-report "<运行目录>/player-rev2"
cargo run -q -p me-player -- --nographics --project "<运行目录>/author" --script-execution-priority-report "<运行目录>/player-author"
```

首次交付的合入前回放产物保留在主工作区 `tmp/docs-artifacts/script-execution-priority/task_e9ef1e47/run-158ef73b4fc3d4369f88369085e14e17/`。用合入后的 Editor 按上述命令重新生成 `MSCENE46` 成品。共享用例每端从独立会话执行两次，按稳定 ID 比对回调，重复层级键用例读取本端运行实体键。报告包含帧、固定子步号、事件序号、源码修订、热重载提交点、Inspector 事务深度和场景指纹。退休探针从已成功执行的只读回调取证。

| 实测入口 | 结果 | JSONL SHA-256 |
| --- | --- | --- |
| Editor Debug，无头回放及 200 px 离屏抓帧 | 退出 0，36 会话、1,392 条回调 | `1670ebbfcdd4f73f8dc956c01ebcd3b7d6e328a644388dc0f331ae86a3b8ad63` |
| Player Debug，Cooked Rev1 | 退出 0，20 会话、696 条回调 | `f29afb649e1e8442a9cc117106119534956a065e0402df8a7511852937554058` |
| Player Debug，Cooked Rev2 | 退出 0，18 会话、640 条回调 | `a352a7354a1fe160c259d4967a917b4f3360325499bbd464cbe6e8fd7e25212b` |
| Player Debug，作者编辑后的成品 | 退出 0，2 会话、58 条回调 | `48252bb0a5f10128fe6e353ea486c932ef5ec5ee5c7b1c38a2c87b2f37f97404` |

Rev1 源码和场景指纹两端一致，64 个共享检查点的稳定 ID、槽 ID、顺序、固定步和源码修订逐条匹配。等值时按原序，整数边界双阶段实测为 `A B D C`。禁用与恢复、退出及惰性 Start 的回调序列通过。成功热重载在第 3 帧、第 2 固定步发布，暂停 Step 后恢复的用例在第 4 帧、第 3 固定步发布。语法错误和初始化异常的候选均被拒绝，旧代序列保持一致。

Inspector 在 200 逻辑像素下输入宽 179 px，边界值、错误提示及 Play 只读态均有离屏证据。三次有效编辑留下 3 层撤销，等值、拒绝、取消和锁定均保持栈深。作者保存重开的 RON BLAKE3 为 `919c7a47bb36e8b03314c526480bb5148a0a08f90ec446341b8d1156fc5d8253`，Player 已验证该编辑的二进制成品。

首轮 Prefab 用例输入了两个根实体，引擎按规则拒绝。改为单根子树后定向复测通过。共享 `target/` 曾命中其他工作树的脚本槽与 Canvas 接口缓存。最终无头验证在受管队列内刷新对应源码时间戳后构建，继续复用了共享增量目录。

## 合入预检返工

按要求执行 `git merge -X ignore-cr-at-eol rewrite/v2`，退出 0。平台同步提交 `d489be1` 已含主线 `abeccee`，Git 无未合并条目。检查了 `crates/me-player/src/args.rs`、`crates/me-scene/src/format/legacy.rs`、`crates/me-scene/src/format/legacy/v43.rs` 和 `crates/me-scene/src/format/legacy/v44.rs`。Player 保留脚本优先级与 Rigidbody2D 插值的无头入口，旧档保留冻结槽与冻结刚体的组合。

主线已有的 `MSCENE45` 保存 Rigidbody2D 插值和旧槽布局。新增 `crates/me-scene/src/format/legacy/v45.rs`，字段顺序与归档属性逐项对照主线写入定义。用例覆盖 45 版非空脚本槽、Rigidbody2D 插值、RectMask 软边和重新保存。43 版回归同时检查文本溢出与非空旧槽。合入后的 Cook 夹具使用 `MSCENE46`。

在 `abeccee` 集成基线上，`cargo check -q -p me-player --message-format=short` 和 `cargo check -q -p me-editor --message-format=short` 均退出 0。执行 `cargo test -q -p me-scene --lib format::legacy::`，退出 0，13 通过、0 失败，覆盖 43 至 45 版受影响的二进制读档。

再次执行指定合并命令并纳入 `rewrite/v2` 的 `42e5858`。在合并提交 `d1930f6` 上复查了 `me-player`、`me-editor`，两条单包 `cargo check` 均退出 0。这次主线更新涉及 Canvas 和 RuleTile，归档迁移代码一致，沿用上述 13 项归档单测结果。合并预检退出 0，暂存区无冲突条目。

## 待批次验证

冻结 Release Editor 和 Player 的跨包回归由 `task_3bb5a493` 执行。200 逻辑像素的正式视觉走查由 `task_6b1c049a` 执行，复用三张离屏图和 Inspector 布局断言。
