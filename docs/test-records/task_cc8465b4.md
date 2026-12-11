# task_cc8465b4 · Canvas 本地化 Float 精度标签

按 [UE 规格 §3.2、§5.2](../designs/canvas-localization-ue.md) 修复 `BonusLabel` 的 Float 参数。基线复现见 `d35caca:docs/test-records/task_95567b32.md` 首节。

## 变更范围

- `crates/me-editor/src/localization_ui.rs` 在精度框内绘制常驻 `Prec`，通过内边距为数字留出独立区域。标签不拦截指针，精度框沿用原控件 ID 和编辑事务。
- `crates/me-editor/src/localization_table_ui.rs` 适配共享标签构造函数返回控件 ID 的签名，维持词条错误分支的原有行为。
- `crates/me-editor/src/headless_localization_routes.rs` 与 `crates/me-editor/src/headless_localization_workspace.rs` 在作者入口回放中核对默认 `2` 和提交后 `6` 的字形数量、边界、裁切和命中，并复用双框编辑、精度范围和单步撤销断言。

## 定向验证

在任务工作树运行，复用主工作区的共享 `target/`。

```powershell
cargo run -q -p me-editor --bin me-editor -- --nographics --verify-localization-author-routes tmp/docs-artifacts/task_cc8465b4/author
git diff --check
```

Debug 离屏作者入口回放退出 `0`，9 个用例通过，`failures=[]`。`git diff --check` 退出 `0`。首次编译因标签构造漏传字体与一个调用分支的返回类型不匹配退出 `101`，修正后以本次回放为准。

880×640 下实测矩形采用 `[x, y, w, h]`。

| 区域 | 实测矩形 | 判定 |
| --- | --- | --- |
| Inspector | `[680,69,200,547]` | 左右各 8 px 内边距 |
| 值框 | `[688,331,124,24]` | `(750,343)` 实点获得焦点 |
| 间距 | `[812,331,4,24]` | 双框横向溢出、重叠均为 0 px |
| 精度框 | `[816,331,56,24]` | `(844,343)` 实点获得焦点 |
| `Prec` 标签 | `[822,331,23,24]` | 两帧各完整绘制 4 个字形，标签中心命中精度框 |
| 默认 `2`、提交后 `6` | `[848,339,7,9]` | 两帧各完整绘制 1 个数字字形，均与标签区域分离 |

值输入 `132.25`、精度输入 `6` 或 `0` 各新增一笔事务，单次 Ctrl+Z 恢复原值与精度，深度为 `[0,1] → [1,0] → [0,1]`。越界精度 `7`、`-1` 保留原值和事务深度。

报告与原帧已留存于主工作区的 `tmp/docs-artifacts/task_cc8465b4/author/`，复制前后 SHA-256 一致。

| 原件 | SHA-256 |
| --- | --- |
| `editor_localization.json` | `f566ba80e295db19791c3d6394c2c5a107e5a9f4d016eb557628534d4058fac8` |
| `author_float.png` | `36c520234990420db330d1f5f93cd1a0e52dab78fb7c493e4b5268d37d3a87fa` |
| `author_float_precision_6.png` | `5b64a4dba34f638891af91767d458b615045edb5223d4478f9654d72f7a9551d` |

## 待批次验证

集成候选运行完整本地化门禁。宽栏和 Play 只读状态未纳入本次 Float 窄栏字形断言。
