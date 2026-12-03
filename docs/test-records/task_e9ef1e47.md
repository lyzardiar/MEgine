# task_e9ef1e47 · QuickJS 脚本槽执行优先级

规格见 `docs/designs/script-slot-execution-priority.md` §1–5。实现从 `MSCENE44` 升到 `MSCENE45`，历史槽档案各自使用冻结布局。零值按原层级、运行实体键和槽向量下标打破并列，固定步和帧更新在各自同步后冻结派发表。Prefab 记录区分继承槽的整槽覆盖与本地新增槽，保留既有新增槽冲突分配和恢复入口。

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
| `cargo test -q -p me-scene --lib script_priority` | 首轮退出 1，MSCENE28 和 MSCENE44 两项迁移通过，Prefab 测试输入有两个根实体。Prefab 夹具已改为单根子树，定向复测进行中 |
| `npm run check:asset-meta` | 退出 0，检查 75 个资产，缺失、未跟踪及错误各 0 |
| `python scripts/check-arch.py` | 退出 0，25 个 crate，34 个文件长度提示 |
| `git diff --cached --check` | 退出 0 |

## 无头复现

在仓库根目录运行，Editor 会将作者夹具复制到独立运行目录，以生产场景编码器生成 `cooked-rev1` 和 `cooked-rev2`。Player 读取该目录中的场景二进制及对应源码。直接把下列 `<运行目录>` 替换为 Editor 输出的 `run-*` 路径。

```powershell
cargo run -q -p me-editor -- --nographics --verify-script-execution-priority tmp/docs-artifacts/script-execution-priority/task_e9ef1e47 --capture-script-execution-priority
cargo run -q -p me-player -- --nographics --project "<运行目录>/cooked-rev1" --script-execution-priority-report "<运行目录>/player-rev1"
cargo run -q -p me-player -- --nographics --project "<运行目录>/cooked-rev2" --script-execution-priority-report "<运行目录>/player-rev2"
cargo run -q -p me-player -- --nographics --project "<运行目录>/author" --script-execution-priority-report "<运行目录>/player-author"
```

原始 JSONL 和 PNG 保存在 `tmp/docs-artifacts/script-execution-priority/task_e9ef1e47/`。共享用例每端从独立会话执行两次，按稳定 ID 比对回调，重复层级键用例读取本端运行实体键。报告包含帧、固定子步号、事件序号、源码修订、热重载提交点、Inspector 事务深度和场景指纹。退休探针从已成功执行的只读回调取证。

## 待批次验证

冻结 Release Editor 和 Player 的跨包回归由 `task_3bb5a493` 执行。200 逻辑像素的正式视觉走查由 `task_6b1c049a` 执行，复用三张离屏图和 Inspector 布局断言。
