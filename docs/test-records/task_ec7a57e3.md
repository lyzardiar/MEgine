# CapsuleCast2D 与无头验收入口（`task_ec7a57e3`）

## 集成范围

- 集成基线 `5b12e885b4da6d9fbb32851fd001fcad54dca29b`，包含规格合流 `dd985a2` 与物理 `0cc6335`、QuickJS `ef58d0f`、夹具 `02ca7db`、探针 `cc8545c` 四份合流提交。各子任务执行记录见 `subtask_f9e60b9f.md`、`subtask_a0c1ca48.md`、`subtask_ed472001.md`、`subtask_5edf42d8.md`。
- `crates/me-physics/src/capsule_cast2d.rs` 负责查询，`crates/me-physics/src/world2d/edge.rs` 提供实际开放边线段。先选每实体的最早几何接触，再按全局最短距离的 `1e-6` 窗口、层级顺序及实体位序决胜。`crates/me-physics/src/capsule_cast2d/tests.rs` 记录定向几何用例。
- `crates/me-script/src/physics_2d.rs`、`host_api.js`、`sdk_behavior.d.ts` 与 `crates/me-scene/src/script_host.rs` 共用生产 QuickJS 桥，处理必填轴、过滤和只读返回。`assets/physics-2d-capsule-cast/` 提供固定源场景、脚本及各自的 `.meta`。
- `crates/me-scene/src/capsule_cast_2d_probe.rs`、`crates/me-editor/src/headless_capsule_cast_2d.rs`、`crates/me-player/src/capsule_cast_2d_replay.rs` 采集 F0 与固定步 1～3。集成时在探针和 `scripts/verify-physics-2d-capsule-cast.py` 固定每组样本数，在 Player 正式启动入口显式启用无头音频后端，并以 `crates/me-scene/src/capsule_cast_2d_probe/tests.rs` 覆盖源夹具经过生产脚本桥的路径。

## 定向检查

- 复用物理子任务定向结果。`cargo test -q -p me-physics capsule_cast2d::tests` 退出 0，11 通过、0 失败，覆盖 CC-01～07、同层级实体位序、反序注册、复合体多子块和开放边。
- 复用 QuickJS 子任务定向结果。`cargo test -q -p me-script capsule_cast_2d` 退出 0，3 通过、0 失败，覆盖双入口、过滤和非法参数、热重载快照限制及 SDK 签名。
- `Get-Content assets/physics-2d-capsule-cast/assets/scripts/CapsuleCastChecks.js -Raw | node --input-type=module --check` 退出 0。`npm run check:asset-meta` 检查 152 项，零缺失及错误，退出 0。场景及脚本的 `.meta` 与各自资产同时存在于候选。
- `python -B tmp/docs-artifacts/task_ec7a57e3/comparator-smoke.py` 退出 0。合成完整回执退出 0，八种异常回执均按预期退出 1，含双端同时漏样本、重复用例、重复样本、失败、错步、稳定 ID 偏差及超出容差链。`tmp/docs-artifacts/task_ec7a57e3/comparator-smoke.log` 的 SHA-256 为 `fa64c2904938dd75963176ac208eec572ee6e4c6222dfb458a23387f68b5d7fd`。

## 冻结候选交接

`task_60943c2a` 从合流后的同一 SHA 冻结 Windows Editor、Player、CLI 并 Cook 固定夹具。`task_71deac4f` 使用独立源输入和 Cook 包执行下列命令，隔离 Player 对作者工程的访问，核验包内 `.mscene.bin` 和脚本资源。记录候选、二进制、源夹具及 Cook 包的 SHA-256、各命令退出码和原始回执。`task_cf051cc7` 复用同一冻结候选执行 CC-R 射线、圆形和旋转盒扫掠回归。

```powershell
$candidate = 'tmp/shared-release-candidates/<shortSha>'
$out = 'tmp/docs-artifacts/task_71deac4f'
$source = 'assets/physics-2d-capsule-cast'
$cook = Join-Path $out 'cooked'
& (Join-Path $candidate 'me-editor.exe') --nographics --verify-physics-2d-capsule-cast (Join-Path $out 'editor') --capsule-cast-project $source
crew-build -- (Join-Path $candidate 'me-cli.exe') build $source --target windows --out $cook
& (Join-Path $candidate 'me-player.exe') --nographics --verify-physics-2d-capsule-cast (Join-Path $out 'player') --capsule-cast-project $cook
python -B scripts/verify-physics-2d-capsule-cast.py (Join-Path $out 'editor/capsule-cast-2d.json') (Join-Path $out 'player/capsule-cast-2d.json')
```

批次待测项为冻结 Release 源／Cook 双端实跑、回执对账和 CC-R。实现阶段的风险集中在正式 Cook 资源解析与 Editor、Player 各自的完整启动路径，由同版批次消除。
