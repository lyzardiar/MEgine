# task_bbefbf14：开放边缘独立真值与旧档夹具

- 范围：`crates/me-scene/tests/fixtures/edge-collider-round3/`、`crates/me-scene/tests/edge_round3_legacy.rs`、`scripts/check-edge-round3-truth.py`。
- 真值：`ec01-09.truth.json` 固定 §5 九个用例完整契约和共用配置，另附可独立计算的几何、事件与场景坐标。`python scripts/check-edge-round3-truth.py` 退出码 0；该脚本不运行引擎、不验证真实物理轨迹。
- 旧档来源：基线 `6daeacc9284a036453f3f9570a1373d11d860809`；此工作树 HEAD `870acb23a62f9ec971c6c4e7131884c847f57885` 相对于该基线的 `crates/me-scene`、`crates/me-physics`、`Cargo.lock` 无差异，工作树差异仅本测试和夹具。场景源 `legacy-source.mscene.ron` 从基线既有 `polygon-collider-pc08-v33.mscene.ron` 补第五个 Polygon 和 Prefab link；通过相同基线代码先升级再导出，生成 `legacy61.mscene.ron` 和 `legacy61.mscene.bin`，二进制头 `MSCENE61`。Prefab 和变体分别为 `legacy.prefab.ron`、`legacy-variant.prefab.ron`。
- 生成：在上述基线代码环境运行 PowerShell `$env:EDGE_WRITE_BASELINE='1'; cargo test -q -p me-scene --test edge_round3_legacy`。首版测试退出码 0：1 passed；验证 BIN/RON 等值、五实体、Prefab link 与 prefab 解析。
- 补充验证：`cargo test -q -p me-scene --test edge_round3_legacy` 退出码 0，1 passed；另外确认五个实体位置和 Prefab 变体覆盖形状、偏移。
- SHA-256：
  - `ec01-09.truth.json`：`3c7fb1d396b47a98e65896df94cc459dc3dc7b68d9488a1a0c654ca66e630f82`
  - `legacy-source.mscene.ron`：`71382a8924f9bbefd3c8aeac993a004103acd411d146f89db40a19f1098dada1`
  - `legacy61.mscene.bin`：`ccca0cac79761c27355a051cb4239dfa69d36f54c7467c760156c4749f825311`
  - `legacy61.mscene.ron`：`2bd1833b19159f286ae21663d0168ee875879ab9eadc748a34eea578cd8a491d`
  - `legacy.prefab.ron`：`cb61aea325bab220a40cabbaf13272f3118038e0e45e262ec21e5b57cc9ed858`
  - `legacy-variant.prefab.ron`：`a19015e72c4253424a9d15d9498e66da7684d1b236524d53ae8effd398ac4aae`
- 待共享候选验证：EC-01～09 实际引擎行为、双端查询与固定步、Scene 操作、旧档迁移及未知魔数/截断。规格内轨迹容差为验收条件，不是本任务实测结果。
