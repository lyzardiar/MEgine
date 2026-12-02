# Prefab 变体覆盖来源与写回反馈走查

任务 `task_c0658a1a`。按 [Prefab 变体 §2～3](../designs/prefab-variants.md) 和 [Prefab Apply UE §2～4](../designs/prefab-apply-ue.md) 验收。此分支交付本记录。核对 `assets/prefab-variants/`、`scripts/generate-prefab-variants-fixture.py`、`crates/me-editor/src/headless_prefab_overrides/variants.rs`、`crates/me-editor/src/headless_prefab_overrides/variants/observe.rs`、`crates/me-editor/src/headless_prefab_overrides/variants/invalid.rs`、`crates/me-editor/src/headless_prefab_overrides/apply/ui.rs`，以及同 crate 的 `inspector_prefab_tests.rs`、`inspector_prefab_apply_tests.rs`、`inspector_prefab_variant_asset_tests.rs`。

复用 QA 签收 `2988e6c` 交接的 Windows x64 Release Editor／CLI `9ee3cdd`。交接清单、Editor、CLI、原回放证据与 PV-08、Android GLES 回执均复算匹配。冻结 Editor SHA-256 为 `ad1c6db72922f5f18d85c3237acea3c580d8731b190e669db7459c9cf1db5a68`。六实例和生成器相关 12 个 Git 跟踪文件逐字节匹配该候选。

| 检查项 | 实际判定 |
| --- | --- |
| PV-01／02 三层来源 | 通过。B0／A1／A2／A3／C1／C2 的基线颜色来源依次是 Base／Variant／Instance／Variant／Base／Instance，色值为 R／G／Y／G／R／M。基础与 V1 同值时 A1 仍显示 Variant。六实例的内部引用按各自实例身份解析。 |
| PV-03 实例还原 | 通过。A2 的颜色还原到直接模板 V1，Y→G，本地颜色键清除。六点为 B／G／G／G／B／M。源文件指纹保持，Undo／Redo 每次移动一笔并重放覆盖。 |
| PV-04 路径、影响与写回 | 通过。确认显示 Write target `assets/prefab-variants/Prefabs/V1.prefab.ron`、Base path `assets/prefab-variants/Prefabs/B.prefab.ron`、1 个颜色写回项、3 个链接实例、另外 2 个会更新、0 个同源实例保留该字段本地覆盖。只写 V1，保留 GUID 和侧车字节。A2 本地键清除，六点为 B／Y／Y／Y／B／M，C2 的独立覆盖保留。 |
| PV-05 变体还原 | 通过。确认显示将写 V1、以 B 为基础、清除 1 个键、更新 3 个链接实例。六点为 B／B／B／B／B／M，三个 A 槽回到 Base。Undo／Redo 各一笔恢复文件与场景。 |
| PV-04／PF-AP-05 冲突重审 | 通过。B 与 V1 的四种跨文件 Undo／Redo 冲突均拒绝写入，场景与历史游标保持并提示 Review Changes。普通 Apply 确认期间外部改写触发 `Prefab or overrides changed`，重审返回 Cancel 焦点，须再次明确确认才写盘。变体确认期间基础指纹改动由程序任务 `task_95606711` 的源码探针补证。 |
| PV-06／PF-AP-05 缺失与重扫 | 通过。缺 B 时保持物化视图和 Stored 来源，Apply／Revert／实例化禁用。失效期 A3 本地编辑保留为 Instance，同路径异 GUID 仍拒绝解析。原 GUID 重扫后六点恢复 R／Y／Y／C／R／M，A3／C2 本地覆盖保留。写回成功但场景刷新失败时有独立提示，重扫前后源、侧车和源修改时间一致。 |
| PF-AP-06 窄栏 | 通过。冻结回放 880×640、Inspector 200 px、浮层 192 px、净宽 180 px，8 组布局横溢出均为 0、按钮中心 16/16 命中、高 ≥24 px，未见重叠。覆盖字段、组件、整实例确认及 Retry／Re-scan。长路径产生多行，Tab／Esc 和取消返焦由回放验证。变体资产三类还原确认的窄栏命中由程序任务 `task_95606711` 的源码探针补证。 |

## 执行与结果

从仓库根目录执行，`$editor` 与 `$cli` 从 QA 清单读取。使用工作树内的新输出目录，首次指向主工作区的绝对路径被输出校验拒绝（退出 1）。改用下列工作树相对路径后通过。

```powershell
python -B scripts/generate-prefab-variants-fixture.py --check
& $editor --nographics --verify-prefab-variants tmp/docs-artifacts/pv-c0658a1a/replay --prefab-cli $cli
cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-editor.debug=0 -- prefab_variant_inspector_sources_and_recovery prefab_variant_asset_200px_actions_open_shared_confirmation_and_cancel_cleanly prefab_apply_variant_ --test-threads=1
```

- 夹具检查退出 0。冻结回放退出 0，PV-01～07 共 28 步、PF-AP-01～06 共 24 条操作观察全部通过。与 QA 原回放逐步比较，两档 Game 的采样值与全帧 RGBA 指纹完全一致，PV-06 两张 PNG 指纹逐字节一致。PV-08 与 Android 继续使用 QA 签收证据。
- 复核程序候选 `9acbac2` 的定向日志。首轮 11 通过、1 失败，失败为测试夹具点击前未关闭现有浮层。修正测试操作后目标用例 1/1 通过、退出 0。本轮补跑命令在共享队列中取消，未执行编译或测试。同步保留两张 PV-06 Game 图及静态 880×640 的 V1 资产页。确认、冲突与重扫的动态界面证据来自生产 UI 树和操作回放。
- 待批次验证保留 QA 的原生窗口焦点、系统 DPI／真实分隔条拖动及原生 IME／剪贴板覆盖。当前 200 px 数据为逻辑布局和无头输入回放，原生焦点与 DPI 风险未扩大到本轮判定。

主工作区原始证据位于 `tmp/docs-artifacts/testing-batches/prefab-variants/task_c0658a1a/`，含复现 argv、退出码、六实例报告、Apply 布局报告、抓帧和校验脚本。[证据回执](../../tmp/docs-artifacts/testing-batches/prefab-variants/task_c0658a1a/receipt.json)
