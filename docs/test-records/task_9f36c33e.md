# task_9f36c33e 场景叠加实体计数

## 根因与修复

- 对账输入为 `tmp/docs-artifacts/task_3a3aeb72/producer-26904f0-20261205022453111/{editor,player}/verification.json`。旧 A1 `load-by-index` 双端均报 `64 → 64`，但命名活跃实体分别为 Editor `6 → 11`、Player `5 → 10`。Editor 的基线另含一项 Stop 验证用的未保存对象。
- 双端 5 个新增实体的场景实例代次均为 `2`，Outpost 仍为 `1`。Additive 根与子保留本地 ID `100/101`，运行时记录 ID 则重映射为 `1/2`。Child、Texture 103、Texture 104 的父句柄均为当前 Additive 根。所有原有命名实体的证据保持一致。Outpost 句柄在 Editor 为 `00000000ffffffdd`，在 Player 为 `00000000ffffffe7`，脚本计数均为 `1 → 1`。两端均记录 Additive 的 `awake → enable → start → firstTick`。
- `crates/me-scene/src/scene_switch/verify_additive/observe.rs` 原用 Bevy 0.20.1 的 `Entities::len()` 统计已分配索引。载入使用已有索引空间时，存储长度保持不变，计数断言误报主场景被替换。首次改用 `World::entity_count()` 后，Player 退出 `0`，Editor 在 A1 `increment-main` 报 `53 → 54`、退出 `1`，该步原有场景实体证据保持一致，脚本计数正常递增。世界总数也包含 ECS 资源实体，因此最终统计当前已生成且无 `IsResource` 标记的实体。`crates/me-scene/src/scene_switch/verify_additive/flow.rs` 的帧边界断言采用相同口径，并对加载、卸载的计数差额给出独立诊断。改动位于双端共享验收层。
- 首次 Editor Debug 复跑在输出 JSON 前主线程栈溢出，Windows 退出码 `-1073741571`。原始日志见 `tmp/docs-artifacts/task_9f36c33e/debug-editor/initial-run.log`。`crates/me-editor/src/play_scene_switch/verify_additive.rs` 沿用仓库其他离屏探针的 8 MiB 验证线程，验证入口继续同步等待结果。

## 定向复跑

仓库目录下通过继承的 Cargo 环境运行，最终 Editor 与 Player 使用本轮 Editor 生成的同一沙箱。现有入口按场景顺序执行，用 A1 和 A3 行判定本任务。中间版本的原始报告、日志和退出码保存为对应输出目录下的 `world-count-*` 文件。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_9f36c33e'
cargo run -q -p me-editor -- --nographics --verify-additive-scene "$out/debug-editor"
cargo run -q -p me-player -- --nographics --verify-additive-scene "$out/debug-player" --project "$out/debug-editor/sandbox"
python "$out/audit_reports.py"
```

| 宿主 | 退出码 | A1 索引载入 | 首次卸载及 A3 两轮卸载 | A3 两轮再载入 | Outpost 句柄 |
| --- | --- | --- | --- | --- | --- |
| Editor | 0 | 8 → 13 | 13 → 8 | 8 → 13 | `00000000ffffffdd` |
| Player | 0 | 7 → 12 | 12 → 7 | 7 → 12 | `00000000ffffffe7` |

两端 Outpost 实例代次为 `1`，启动时脚本计数为 `0`，首次点击后为 `1`，后续加载及卸载期间保持 `1`。Additive 三次载入的实例代次为 `2/3/4`，五个实体均取得不同的新句柄。卸载后报告中无对应活跃实体，子节点和两个纹理节点在每次加载后均指向本轮 Additive 根。最终 Editor 27 步通过，Player 26 步通过、1 步 Editor Stop 不适用，均无失败。独立报告核对脚本退出 `0`，25 个沙箱输入在最终 Player 运行前后指纹一致。

交 `task_3a3aeb72` 消费的本地证据位于 `tmp/docs-artifacts/task_9f36c33e/`。双端子目录各含 `run.log`、`exit-code.txt`、`verification.json`，根目录含 `audit_reports.py`、`audit-summary.txt`、`sandbox-final.sha256`。最终回执 SHA-256 如下。

- `debug-editor/verification.json` `995d05829ae1d2def7d0c511cbede2954ce48f7eb64bf32fa747d583f59e0d2a`
- `debug-player/verification.json` `b250cb3df1f807538e23920876c60e73a9a5f20955acefafaf07ba228bd13979`
- `debug-editor/editor-additive-rollback.json` `c873409538eddbec17fd0fe6c8d4ba59ff7e7aeed14cb178a87f24ab5853f0d4`

`git diff --check` 退出 `0`。剩余 Release、打包 Player 与跨包回归由批次验证执行，本记录结论适用于共享缓存下的 Debug 离屏入口。
