# task_a85190da 2D 相机多边形边界规格验证

- 变更路径为 [凸多边形边界规格](../designs/camera-2d-polygon-confiner.md)及本记录。本单为规格交付。
- 基线核对执行 git merge-base --is-ancestor e8ef297 HEAD，退出 0。已验收的 CF-02 覆盖矩形。第 1 轮明确将多边形留待后续，当前固定步、显示复查和像素网格仍只接收矩形。正式历史结果见[批次台账](../testing-batches.md#正交-2d-跟随相机接续-task_180d0e5c)。
- 本次执行 python -B tmp/docs-artifacts/task_a85190da/verify-spec.py，退出 0。独立探针检查 CPC-01～08 的数值或拓扑规则、旧 RON/BIN 见证存在性、9 个连续编号和 11 个本地链接目标。探针及原始输出位于 tmp/docs-artifacts/task_a85190da/verify-spec.py 和 tmp/docs-artifacts/task_a85190da/spec-check.log。
- 提交前执行 git diff --cached --check 和 git diff --cached --name-status -- docs，均退出 0。暂存范围仅含规格和本记录。
- 待实现后按 CPC-01～09 验证真实出图和双端一致性、无固定步及暂停改尺寸、零尺寸挂起、档案往返和编辑事务。重点核对显示复查与实际渲染是否读取同一投影、切回矩形时是否恢复像素参考网格。历史候选的通过数据继续作为矩形对照。
