# task_afbade2f · SW-05 导航与绑定摘要

按 [换装 UE §2～5](../designs/sprite-skinning-2d-part-swap-ue.md#2-无效绑定与损坏候选) 和 `task_657f81f8` 的复现修复两个问题。

- `crates/me-editor/src/inspector_skin2d/swap_view.rs` 按实际字体测量 `Select Root` 并预留按钮内边距，保留常规同行、窄栏独占一行及现有导航顺序。组根无效绑定摘要使用已保存的作者部件，库可解析时显示部件名及 ID，随后显示具体原因和静态回退。
- `crates/me-editor/src/headless_skinning_2d/swap.rs` 核对按钮文案实际可用宽度、焦点滚入 Inspector、Tab／Shift+Tab 和 Enter 选中组根。缺失切片回放滚动到组根成员摘要后抓帧。
- `scripts/verify-sprite-skinning-2d-swap.py` 将导航检查点及两档缺失切片摘要纳入 SW-05 脚本，核对受损部件和正常成员的文案及抓帧范围。

## 本次定向检查

`cargo build -q -p me-editor --bin me-editor` 复用主工作区 Debug `target/`，退出 0。构建输出有既有未使用代码警告。`python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` 退出 0，核对 7 对资产、3 组网格、6 帧探针。`git diff --check` 退出 0。

复现命令为 `python -B tmp/docs-artifacts/task_afbade2f/repro.py "$env:AGENTCREW_SHARED_CARGO_TARGET_DIR/debug/me-editor.exe"`，退出 0。脚本使用独立项目副本，调用 `me-editor --nographics --verify-sprite-skinning-2d-swap <mode> <project> <scene> <output>`。缺失切片变体引用 Amber #202 的切片 999，仅 Sleeve 使用静态 SpriteRenderer，Badge 仍正常蒙皮并显示 `Ready · Green #101`。

| 栏宽 | 回放 | 退出码及判定 | `steps.jsonl` SHA-256 |
| --- | --- | --- | --- |
| 340 px | `inspect` | 0，标签可用宽度 64 px，文字完整且可键盘选中组根 | `15eef6f3a8438f5d21ae54654c8442693178feb8c7b01694b8e9b471ac29b1c9` |
| 200 px | `inspect-narrow` | 0，标签可用宽度 170 px，文字完整且可键盘选中组根 | `5455e677f6676a0dce015554d4110c8e00e204e97e3a7f36794787cb21679aec` |
| 340 px | `fault` | 0，组根显示 `Amber #202`、`missing slice ID 999`、`Fallback: static SpriteRenderer`，Badge Ready | `f70f60c17c725ef40e19abb50688e0debfb7f0a5a8525cbd151bb4771ac17a5d` |
| 200 px | `fault-narrow` | 0，同一组根诊断与 Badge Ready 均在抓帧范围内 | `b0661ca69ce9cd3a92f1a3f3a44d9e2eb3c11826bf5e3b402cf5743afee7756d` |

- Debug Editor SHA-256 `4d70eb159bfd28cdec1c460f982530673a59c05f7c67ce5c83c788493ac62d7d`。原始回放、定向帧、`repro.py` 和 `receipt.log` 留在主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_afbade2f/`。`receipt.log` SHA-256 `3513ae25d1c2e4cec7fa1ecf740f08553b02f78e79ac7b8cdfea6919c47e8b07`。
- 待批次验证为冻结 Release 候选上的 SW-05 视觉复验。此次正常回放仍执行现有作者事务和 Play／Stop 自动断言。跨包 Cook／Player 及 SW-01～04 由批次覆盖。文字可读性由实际字体宽度与控件矩形断言判定，离屏帧交视觉复验。
