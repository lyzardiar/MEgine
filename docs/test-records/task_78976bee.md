# task_78976bee 验证记录

- 基线：`4389cfc23109b77de11b1ccd236981aa0f82b3b7`；本记录随夹具提交，实际提交以 Git 历史为准。
- 变更：`assets/prefab-nested-instances/` 的 P、C、场景、真值及各侧车和说明；`scripts/generate-prefab-nested-fixture.py`。
- `python -B scripts/generate-prefab-nested-fixture.py --check`：退出码 0；校验四组初态颜色、位置、成员映射、内部引用、覆盖键和四对固定文件及侧车。
- 对 `healthy missing foreign-guid self-cycle two-cycle depth variant-source illegal-path topology` 分别执行 `python -B scripts/generate-prefab-nested-fixture.py --stage <模式>`：均退出码 0，隔离项目产物位于 `tmp/docs-artifacts/task_78976bee/`。
- 范围与风险：以上为固定输入和故障生成检查，未执行 Editor/Cook 解析、PN-01～05 行为或帧比较；由共享候选 `task_7592b0ce` 验收。当前工作树尚未包含嵌套实现，不能将静态检查宣称为双端通过。
