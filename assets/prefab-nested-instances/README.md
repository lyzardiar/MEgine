# 单层嵌套 Prefab 共用夹具

本目录对应 `docs/designs/prefab-nested-instances.md` §1、§4。`Prefabs/C.prefab.ron` 是红色源，内部 12 指向 Image 11；`P.prefab.ron` 的 L（20–22）和 R（30–32）分别映射 C 的 10–12，L 的颜色覆盖为绿。`scenes/TwoInstances.mscene.ron` 两份 P 的根为 100、200，P2.L 的场景颜色键为黄。`repros/pn-truth.json` 固定两端共用的路径、GUID、四组映射、引用、像素及 PN-01～05 颜色真值。

在仓库根目录执行 `python -B scripts/generate-prefab-nested-fixture.py --check`，定向检查固定文件、侧车和初态。脚本依赖同仓库 `scripts/generate-prefab-variants-fixture.py` 的 RON 生成辅助函数。采用 Overlay、ConstantPixelSize、左上锚点；两种分辨率均按真值中的物理像素采样。

## 隔离复现

执行 `python -B scripts/generate-prefab-nested-fixture.py --stage healthy` 创建全新隔离项目，打印项目路径；Editor 与 Cook 均应使用该路径的同一场景及 P、C。每次独立执行 `--stage <模式>` 可创建故障项目：`missing` 缺源、`foreign-guid` 同路径异 GUID、`self-cycle` 自指、`two-cycle` P→C→P、`depth` P→C→D、`variant-source` 变体子源、`illegal-path` 非法路径、`topology` 子源拓扑改变。所有副本位于 `tmp/docs-artifacts/task_78976bee/`，不会改写固定源。恢复测试在副本中保存原 C 和原侧车后注入，再以原 GUID 恢复或移动源并重扫；发布失败保留旧产物应在副本中另行验证。

PN-02 从健康副本修改 C 颜色并按规格执行 Revert/Undo/Redo；PN-03 从 C 为蓝的干净状态 Apply P2.L；PN-05 从 PN-03 正常态 Cook，按真值比较两尺寸及 Editor/Player 全帧。操作和渲染结果由共享 Release 任务 `task_7592b0ce` 实测，本夹具检查不代替双端验收。
