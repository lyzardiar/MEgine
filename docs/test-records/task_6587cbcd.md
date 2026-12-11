# task_6587cbcd · 2D 接触点查询

## 变更范围

- `crates/me-physics/src/world2d/contacts.rs` 在固定步写回后发布固体求解接触。每点保存两个槽端，查询按本侧定向、按发布层和槽位筛选，并剔除已销毁实体及换代槽。
- `crates/me-script/src/contacts_2d.rs`、`host_api.js`、`host_api/bridge.rs`、`host_api/web_dispatch.rs` 和 `sdk_behavior.d.ts` 接入 QuickJS、Web WASM、`ctx` 与 `ME`。结果为冻结的值拷贝。
- `crates/me-scene/src/script_host.rs` 把两个宿主接到同一个原生接触查询。
- `crates/me-physics/src/world2d/contacts/replay.rs` 和 `crates/me-scene/tests/contacts_2d_replay.rs` 提供原生 CT2-01 至 CT2-09 以及实际 QuickJS 场景回调回放。脚本探针为 `crates/me-scene/tests/fixtures/ct2_probe.js`。

## 检查回执

合入预检基线为 `a71c3afabadc6f853907c0882e590cf5e2fcf796`。任务分支在 `e44449f1277ce8a382a98bb22c6a9ed88c31f077` 已包含该基线。执行 `git merge -X ignore-cr-at-eol rewrite/v2` 返回 `Already up to date.`，退出 0。`git diff --check rewrite/v2...HEAD` 退出 0。合并后的 `crates/me-script/src/host_api.js` 保留基线入口和 CT2 包装。复跑 Node 语法检查和包装探针均退出 0，四种入口组合通过。

验证期间基线推进到 `f7d3b22bba8b39e7b4ffb5db9357d542d478d756`，已无冲突合入 `17fdabfb12d14fe71d6fce998c7587884e9d5707`。`git diff --exit-code e44449f HEAD -- crates/me-physics crates/me-script crates/me-scene/tests crates/me-scene/src/script_host.rs` 退出 0，复用物理回放结果。Node 语法和四种入口组合复检均退出 0。

合入 ScrollRect SDK 基线 `95288de06754ed05a00d578627768c3cbe2b2db5` 时，在 `crates/me-script/src/host_api/web_dispatch.rs` 保留接触查询和滚动位置的独立分派分支，合并提交为 `09829052eaed5bdb1ff6f7eff9f85bc41432e071`。`host_api.js` 自动合并，Node 语法、四种 CT2 包装组合及与 ScrollRect 同时调用的四种组合均退出 0。联合探针命令为 `node tmp/docs-artifacts/task_6587cbcd/scrollrect-wrapper-smoke.cjs`。`git diff --check rewrite/v2...HEAD` 退出 0。

合入后首次执行 `cargo test -p me-physics --lib -q ct2_` 退出 101。`rustc` 写入 `equivalent`、`pin-project-lite` 与 `foldhash` 的依赖文件时报告路径缺失（Windows 3），未启动用例。日志为 `tmp/docs-artifacts/task_6587cbcd/physics-replay-post-merge.txt`。

同一命令复跑通过，8 项通过、0 项失败，退出 0。覆盖 CT2-01 至 CT2-09 的双侧结果、稳定排序、实体与槽位失效、事件和读取前后的状态。日志为 `tmp/docs-artifacts/task_6587cbcd/physics-replay-post-merge-retry.txt`。

合入后首次执行 `cargo test -p me-scene --test contacts_2d_replay -q` 退出 101。链接前编译读到的 `me-physics`、`me-script` 依赖元数据缺少当前源码已导出的 CT2 类型与方法，未启动场景回放。日志为 `tmp/docs-artifacts/task_6587cbcd/quickjs-replay-post-merge.txt`。

在共享 `target/` 中加 `--config profile.test.package.me-script.debug=1 --config profile.test.package.me-physics.debug=1` 复验，`me-script` 类型错误消失。`me-physics` 元数据仍缺少 `ContactQuery2D` 和 `get_contacts`，退出 101。日志为 `tmp/docs-artifacts/task_6587cbcd/quickjs-replay-post-merge-retry.txt`。

在 ScrollRect 合并提交上运行 `cargo test -p me-scene --test contacts_2d_replay -q --config profile.test.package.me-script.debug=1 --config profile.test.package.me-physics.debug=1 --config profile.test.package.me-physics.codegen-units=19`，1 项通过、0 项失败，退出 0。8 个样本覆盖真实 QuickJS `ctx` 与 `ME`、双侧真值、零步、销毁、退出、非法参数和深层冻结。日志为 `tmp/docs-artifacts/task_6587cbcd/quickjs-replay-post-merge-physics-refresh.txt`。

`cargo check -p me-script --target wasm32-unknown-unknown --message-format=short` 在同一合并提交通过，退出 0，覆盖 Web 宿主分派及 SDK 类型接线。日志为 `tmp/docs-artifacts/task_6587cbcd/wasm-sdk-post-merge.txt`。Web Player 全链路留待批次复验。

| 命令 | 范围 | 实际结果与退出码 |
| --- | --- | --- |
| `git diff --check` | 差异空白 | 通过，0 |
| `node --check crates/me-script/src/host_api.js` | 共享宿主包装语法 | 通过，0 |
| `Get-Content -Raw crates/me-scene/tests/fixtures/ct2_probe.js \| node --input-type=module --check` | 脚本探针语法 | 通过，0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <本任务新增 .rs>` | Rust 语法解析 | 通过，0 |
| `cargo check -p me-scene --message-format=short` | 原生运行时和 QuickJS 接线类型检查 | 首次退出 1。基线存在重复导入，共享缓存产物缺少当前源码已有的粒子类型。已移除重复导入，并为旧版粒子记录补齐当前 `ring_buffer` 字段的默认值。复检退出 1，Rapier 0.36.1 使用 `COMPUTE_RIGID_IMPULSES`。已修正，最终接线由场景集成回放编译。 |
| `cargo test -p me-physics --lib -q ct2_` | CT2-01 至 CT2-09 几何、双侧法线、排序、失效、事件和读操作 | 首次退出 1，缺少 `bevy_ecs` 导入。补齐后运行 8 项，7 通过、1 失败，退出 1。CT2-07 改用 `despawn_no_free` 和 `spawn_at` 确定性复用索引，合入后复测通过 |
| `cargo test -p me-scene --test contacts_2d_replay -q` | QuickJS 实际场景宿主、回调边界、非法参数及深层冻结 | 初检退出 1，粒子依赖产物缺少当前源码已导出的 `ParticleScriptEmitResult2D` 和 `ParticleScriptEmitTarget2D`，探针未执行。合入后结果见上文 |
| `cargo check -p me-web-player --target wasm32-unknown-unknown --message-format=short` | Web WASM 类型检查 | `me-physics`、`me-script`、`me-scene` 类型检查完成。全链路退出 101，`me-ui-bridge` 的 Canvas 模块与类型缺失等 7 项编译错误阻断 Web Player。详见 `wasm-check.txt` |

`node tmp/docs-artifacts/task_6587cbcd/wrapper-smoke.cjs` 验证了共享包装的 4 种入口组合（原生和 Web 模式各执行 `ctx`、`ME`），退出码 0。覆盖有符号块坐标、Layer 31、非法参数与冻结值。

本地产物为 `tmp/docs-artifacts/task_6587cbcd/static-checks.txt` 、`tmp/docs-artifacts/task_6587cbcd/native-check-initial.txt` 、`tmp/docs-artifacts/task_6587cbcd/native-check-retry.txt` 和 `tmp/docs-artifacts/task_6587cbcd/physics-replay-initial.txt`。

物理失败摘要见 `physics-replay-before-reuse-fix.txt`，QuickJS 编译失败摘要见 `quickjs-replay-initial.txt`，位于同一产物目录。最新复测输出写入 `physics-replay.txt`、`quickjs-replay.txt` 和 `wasm-check.txt`。

## 待批次验证

- 无头 Editor Play、Cooked Player 与 Web 运行时按 CT2 几何真值核对接口。QA 将运行回执保存到 `tmp/docs-artifacts/task_6587cbcd/`。
- CT2-10 在配对忽略功能合入后执行，核对零步快照、首次生效步 Exit 与恢复步 Enter。
