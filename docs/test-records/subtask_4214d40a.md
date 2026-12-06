# subtask_4214d40a：Sprite IK 作者端无头回放

候选 `ba47efd9950393fcdb83a636749be2db49aec15b`（candidate.json 登记），Editor SHA-256 `22b9a074e53d7c8227ea8eeca2a777453d4e8731baa28db7159d1ad825b5e61e`，实测一致。目标 Windows x86_64 Release；工作树 HEAD `ec745d6b67d3b29375ea113ec003e151bf9b2416`，回放源码与候选相同。AMD Radeon RX 6800 XT / Vulkan。

命令（仓库根目录）：`G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/me-editor.exe --nographics --verify-sprite-ik-2d G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/author`。退出码 0；`authoring.txt` 11 项 PASS、0 项 FAIL，固定步输出 18 个样本。独立产物目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/author/` 含回执、geometry.json 和 18 张 Game PNG。日志出现 RigMissing 及字体警告，回放继续且断言通过，尚未定位这些日志的来源，不能将退出码 0 推断为零告警。

逐项判定（PASS 仅指明示的断言，未列内容不视为通过）：
- IK-UE-01：PASS 挂载、绑定、创建目标、Undo、保存重开；K1 固定帧已输出。U1～U3 零次生告警未单独取证。
- IK-UE-02：K1 两弯向固定帧已输出；Flip 按钮、Undo 和 Scene 弧线未取证。
- IK-UE-03：PASS 三关节角度与指定像素、旋环命中、Shift 15° 吸附及 Esc 回滚。
- IK-UE-04：PASS F0/F15 超距、骨长、徽章、像素、Shift 轴锁和 Ctrl 网格。
- IK-UE-05：PASS 死区、像素、靶标优先命中及等长场景对照；未证明所有点击点 100% 命中。
- IK-UE-06：三权重和 F15 固定帧已输出；虚影、扇线、0 ULP 与界面权重读数未取证。
- IK-UE-07：两镜像固定帧已输出；镜像徽章、WorldChirality 切换与 Undo 未取证。
- IK-UE-08：PASS 编辑态删除即帧回退、Missing、Undo/Redo、inactive 与克隆重绑；运行态 F30 删除和稳定 ID 跨代重连也通过。
- IK-UE-09：PASS 目标及权重拖拽提交、取消；包括模拟焦点丢失、Esc 和 Play 中断；Timeline Delete 及 Play/Pause/Step/Stop、Tick 15 与作者状态恢复通过。原生窗口 Alt+Tab 未执行。
- IK-UE-10：多链重叠、零长度、退化变换、InvalidWeights 双端退出码未取证。
- IK-UE-11：PASS 2-by-3 Scene/Game view ID、Game Gizmos 隔离；历史归档、旧 Bend、排序/光照/图集等不在该回放断言中。双端数值/像素对账由 subtask_3d481614 独立记录。
- IK-UE-12：PASS 880×640 / Inspector 200 px 的控件宽度、碰撞、中心命中、诊断栏、部分文字和焦点快捷键隔离；1600×900、1024×720 下的 200 px 几何、全部文字截断及两个门禁脚本未单独取证。

保存重开通过：Ctrl+S 后重开绑定相等且 scene_dirty 为 false；K5 删除与撤销重连通过：恢复稳定 ID、清除 Missing；模拟焦点丢失取消通过：逐位状态、选中、dirty、历史和网格恢复；Play/Pause/Step/Stop 通过：Step 1/60 秒，恢复 Tick 15 和作者域状态。

交付缺口：候选入口仅输出 Game 图片与数值、文本，不保存 Scene 和窄栏状态截图；`crates/me-editor/src/headless_ik_2d/replay.rs:39` 回放仅写 authoring.txt，`inspector.rs:101` 只进行树几何断言。需补充无头 Scene/Inspector 状态导出及上述缺失交互断言后重跑；最小复现为上述命令，检查输出目录无 Scene/Inspector 产物。通用 `--capture-editor` 入口存在，未发现同候选可配置 IK Scene 状态及窄栏的专用输出入口。未取证项并非已判定产品失败。
