# subtask_a547e584 Animator 覆盖层骨骼专项

## 变更与验收范围

- `scripts/verify-animator-override-layer.py` 生成四个独立场景，复用双关节 Sprite Rig 和原 `.meta`。`--bone` 逐案启动 Editor Game 和 Player，保存两端原始 JSON、日志、退出码、可执行文件 SHA-256 和 `bone-comparison.json`。`--check-bone` 可复核现有轨迹并生成 `bone-recheck.json`。
- `crates/me-scene/src/animation_2d/blend_tree_evidence.rs` 通过现有 `--scene` 注册骨骼场景。F0 读取实际 Sprite Skin 关节覆盖，Stop 调用播放器运行时的停止接口后再读取同一实体，记录关节覆盖、有效绑定姿态和两层状态。
- AOL-02～05 专项覆盖权重 `0 / 0.25 / 0.5 / 1`。关节 1 的期望角度依次为 `170° / 175° / 180° / −170°`，按模 360° 比较。关节 2 验证平移和缩放的端点及中间值。Stop 要求覆盖为空、两层状态已清除、两关节恢复各自的绑定姿态。角度及连续分量容差为 `1e-5`。

## 定向检查

| 命令或检查 | 结果 | 退出码 |
| --- | --- | --- |
| `python scripts/verify-animator-override-layer.py --prepare-bone tmp/docs-artifacts/subtask_a547e584/fixture` | 生成 4 个场景及资产侧车 | `0` |
| `cargo test -q -p me-scene --lib override_layer_bone_pose_uses_shortest_arc_and_releases_on_stop` | 1 通过，0 失败 | `0` |
| `cargo run -q -p me-scene --example aol_bone_fixture_probe -- tmp/docs-artifacts/subtask_a547e584/fixture tmp/docs-artifacts/subtask_a547e584/probe` | 单包探针加载 4 个实际场景并生成 F0 和 Stop 轨迹 | `0` |
| `python tmp/docs-artifacts/subtask_a547e584/check-probe.py` | 4 条实际轨迹通过，接受等价角，拒绝 4 项角度、平移、缩放和未释放覆盖的负例 | `0` |
| 用基线与本次脚本分别运行 `prepare()` 并比较文件内容 | 101 个文件逐字节相同 | `0` |
| `git diff --check` | 通过 | `0` |

本地证据在 `tmp/docs-artifacts/subtask_a547e584/`。`probe/` 保存共享 `me-scene` 运行时的原始轨迹。临时探针源 `aol_bone_fixture_probe.rs` 保存在该目录，复跑时可复制至 `crates/me-scene/examples/`。`probe-oracle.json` 的 SHA-256 为 `82161d1776eba1e7fb585fb6d77ceb58f03e65df9d3cb49b62252ebb28e0b276`。

## 待候选验证

在同一冻结候选的两个可执行文件上运行以下命令。记录候选提交和退出码。成功回执应含 4 组双端 JSON 及 4 项通过判定。

```powershell
python scripts/verify-animator-override-layer.py --bone <候选Editor.exe> <候选Player.exe> tmp/docs-artifacts/subtask_a547e584/candidate-bone
```

输出目录须为新目录。用 `--prepare-bone` 生成工程后，可单独运行以下命令定位权重 `0.5`。其余场景后缀为 `0`、`25`、`100`。双端候选实跑由 QA 在合入候选上执行。

```powershell
<候选Editor.exe> --nographics --verify-animator-override-layer <Editor输出> --project <工程> --scene assets/animator-override-layer/scenes/BoneWeight50.mscene.ron
<候选Player.exe> --nographics --animator-override-layer-trace <Player输出> --project <工程> --scene assets/animator-override-layer/scenes/BoneWeight50.mscene.ron
```
