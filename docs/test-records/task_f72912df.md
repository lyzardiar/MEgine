# task_f72912df · CO-06 Release Editor 四帧复验

**通过。** 项目集成主线 `origin/rewrite/v2` 在验收开始时为 `0475c5269f9f4d23134f2949ae636c2380e65f1c`，包含前置提交 `4e5448ee47b21a156a068959c5065f05fa1f8cc2`。现有冻结件均有文档之外的差异，使用共享 `target/` 经受管队列构建并冻结一次 Windows x64 Release Editor。本任务仅提交本分片。验收依据为 `docs/designs/composite-collider-2d-ue.md` 的 CO-UE-02 和 `docs/test-records/task_d3bfd352.md` 的 Release 复跑步骤。

## 四帧及同帧结果

四张原帧均为 880×640，Inspector 矩形均为 `[680,69,200,547]`。逐行文字矩形和有效裁剪矩形一致。抽看两张双栏对照图，来源状态、禁用及丢失原因均完整可读。来源稳定 ID 为 #102，组稳定 ID 为 #100。点和射线各有一组命中、一组空结果，命中归属与同帧轮廓一致。

| `release-scene/scene/` 下原帧 | Inspector | 发布／代次 | 轮廓与点／射线归属 |
| --- | --- | --- | --- |
| `co06-disabled.png` | Independent fallback · Group disabled | 32／无 | 独立回退线，命中 #102 |
| `co06-reenabled.png` | Consumed by group | 48／第 2 代 | #100 外环，命中 #100 |
| `co06-deleted.png` | Independent fallback · Group missing，保留 #100 引用 | 68／无 | 独立回退线，命中 #102 |
| `co06-recovered.png` | Consumed by group | 66→67 首次发布／第 3 代 | #100 外环，命中 #100，#102／#103 旧句柄均已退役 |

夹具先恢复再删除，删除帧发布 68。四张 PNG 的 SHA-256 均与 Scene 回执逐帧一致，完整指纹见 `audit-co06.log`。探针也覆盖了来源不合资格和曲线上限导致构建失败的状态。

## 执行与结果

构建在任务 Worktree 执行，抓帧和审计在共享仓根 `G:/work/github/MEgine` 执行。以下相对证据路径以共享仓根为准。

```powershell
cargo build --locked --offline --release -p me-editor --bin me-editor --message-format=short
$candidate = 'tmp/shared-release-candidates/0475c52'
$proof = 'tmp/docs-artifacts/composite-collider-2d/task_f72912df'
$upstream = 'tmp/docs-artifacts/composite-collider-2d/task_d3bfd352'
& "$candidate/me-editor.exe" --nographics --verify-composite-collider-2d "$proof/release-scene" --composite-collider-scene-only
python -B "$upstream/audit-co06.py" "$proof/release-scene"
python -B "$proof/check-release-identity-and-visual.py" "$candidate/candidate.json" "$proof/release-scene/editor-scene-receipt.json"
```

- 构建退出 `0`。编译耗时 6 分 42 秒，有一条既有 `polygon_vertices.rs` 字段未读警告。见 `build.log`。
- Scene-only 退出 `0`。5 项通过、0 项失败，生成 22 张 Scene 帧。见 `scene-only.log`。
- `audit-co06.py` 退出 `0`。四帧状态、文字裁剪、发布序号、代次、ID、轮廓、点／射线和旧句柄全部对账。见 `audit-co06.log`。
- 候选身份及 9 个夹具复核退出 `0`。实际执行路径和二进制 SHA-256 与冻结清单一致，回执确认 Release 关闭 Debug 断言。见 `release-identity.log` 和两张 `visual-*.png` 对照图。
- CO-03～05 复用 `fff4dcb` 的既有签收证据，另核对旧 Editor 指纹和旧回执的 11 张原帧。旧回执在 `tmp/docs-artifacts/composite-collider-2d/task_23766bd4/run-e11fac31/editor/editor-scene-receipt.json`，SHA-256 为 `1d1341d8d8b9202ddeb4d41ac623f6999ceebf4cad714e02504d625c97470c18`。
- 本次 CO-06 无失败用例、无剩余验收项。Player 沿用既有双端签收范围，本单仅冻结 Editor。

## 候选、指纹与交接

| 文件 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/0475c52/candidate.json` | `d1d50a18c70116b4c48ff2fc272443ba07d42c87ce183bdd4672f6e1138937cc` |
| `tmp/shared-release-candidates/0475c52/me-editor.exe` | `6b1e89ceb8d07573d6096649f67d80780f9073d9ea7368778c06294750fce7b0` |
| 候选 `Cargo.lock` | `f1fb6359d1d5cb4cdab41ee90ee44503d601c63fbef9291640d0a1a03de49801` |
| `release-scene/scene/project/assets/co06-fallback.mscene.ron` | `a276e2735d5b4b41f1ade6260f43251eeb1063e24f44443c282cdf43e3a415d0` |
| `release-scene/editor-scene-receipt.json` | `2dd4a6abe12649da85687718e25c2fdde0b05223ebc2e01f7c29718405eba4ca` |

`task_4731164f` 复用上述冻结 Editor 和同次 Scene 回执。交接索引为 `tmp/docs-artifacts/composite-collider-2d/task_f72912df/handoff-task_4731164f.json`，内含原帧和夹具路径及指纹。
