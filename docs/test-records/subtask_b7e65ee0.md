# subtask_b7e65ee0：既有 2D Sprite 蒙皮离屏回归

- 候选源码：`b0d93dd693affe7536335ac10e3683770d75f1c6`；Release `x86_64-pc-windows-msvc`。候选清单 SHA-256 `814236d9fb8125402590ead8b8f1bf573e8ca8610eee590ec6e1824e18230a7f`。三个二进制哈希与清单一致，运行后稳定。
- 适配器：Vulkan，AMD Radeon RX 6800 XT，vendor 4098，device 29631。
- 范围：`docs/designs/sprite-skinning-2d.md` §6、`docs/designs/sprite-skinning-2d-weight-brush.md` §5 中受影响的既有蒙皮链路；本次不重复笔刷 WB 专项门禁。
- 命令：`crew-build -- python -B scripts/verify-sprite-skinning-2d.py --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/b0d93dd`；退出码 1，24 项通过、7 项失败。
- 通过：Editor SK-02～10 包含挂载绑定、字段编辑、关键帧 Undo、Scene/Clip 独立历史、保存重开、Play/Stop 恢复、非法权重静态回退、未知关节隔离。F0/F15/F30 的 Editor 与 Player 对帧和几何通过，F30 最大世界坐标误差 1.7881393432617188e-7。Player 非法权重按预期退出 1 且无 PNG；Pixel Perfect 的 1280×720、1025×769 均通过，后者偏移 (32,114)。图集 padding 2→8 重烘焙后代际与 rect 改变、作者文件哈希不变、像素一致；缺页源图回退像素一致。Canvas 验证退出 0；`cargo test -q --locked -p me-anim` 退出 0，42 通过、0 失败。脚本、夹具、Cargo 锁文件和 me-anim 目录相对候选无差异；单测在当前工作树执行。
- 失败：Editor `--nographics --verify-sprite-skinning-2d <out>` 退出 1，`crates/me-editor/src/headless_skinning_2d.rs:145` panic：`missing Tl2dBoneKey_1_2_30`。因执行中断，SK-01、SK-12、RIG-UNDO 断言及五张 UI 证据检查失败，不能认定这些未完成项通过。
- 失败：Editor `--nographics --verify-animation-2d-editor <out>` 退出 101，`crates/me-editor/src/headless_anim2d.rs:395` 断言缺少 `AnimSel::instant`。Editor `--nographics --verify-sprite-atlas-editor <out>` 退出 101，`crates/me-editor/src/headless_canvas/atlas/layout_focus.rs:245` 对 None unwrap。最小复现为候选 `me-editor.exe` 分别调用以上三个入口，输出目录指向可写临时目录。
- 证据：`G:/work/github/MEgine/tmp/docs-artifacts/task_32427295/b0d93dd/regression/run-bd9f1f3e1a/`，包含原始报告、日志、帧和工程副本；报告 SHA-256 `d157a6e64de7b99ba898d8e5b29c377cca41843d191d751a000fe9c03e7df85d`。报告内命令保留原工作树路径；复制后的相对产物在共享目录。独立复现另保存在同级 `editor-direct.log` 和 `editor-direct/`。
- 待修复后重测上述失败项及受影响链路；本次未修改引擎代码。
