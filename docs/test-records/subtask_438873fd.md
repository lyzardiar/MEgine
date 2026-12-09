# subtask_438873fd：渲染纹理双端回执复核

- 候选 `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`；清单 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/candidate.json`，父单核准 SHA-256 `b883ce7841e8b6d5b77d4809b3c2ab0b7b2da5cf6e5ecd4d421afb80d0fe33b4`。当前检出 `e43411d9f8f15b4d79ac4c2ee79a392cadb146aa`，`git merge-base --is-ancestor 1225ae0 HEAD` 退出 0。
- 原件根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_8991cd35/a00cbf1/render-texture/`，`reports/compare.json` SHA-256 `f7e30778e6659cf6d2f973d70b76890949273a29d3355aefed1f4b1bf2a6cd44`。原 `compare.log` 记录命令 `C:\Python313\python.exe tmp\docs-artifacts\testing-batches\camera-render-texture\t8991\compare.py`，退出 0；该脚本及原图所在目录已清理，本次无法独立重新计算该批全画幅。
- 本次在仓库根执行 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-editor.exe --nographics --verify-camera-render-texture tmp/docs-artifacts/subtask_438873fd/run`，退出 0；日志 `tmp/docs-artifacts/subtask_438873fd/editor.log` SHA-256 `0255074785acebfd126461d9c533f575202ad145d4d398a32afbcb2bfe16d6b2`。实测 AMD RX 6800 XT / Vulkan；本次探针产物保存在同目录供父单核验。

| 验收项 | 回执判定 |
| --- | --- |
| CRTU-02 | 作者报告通过：2 个配对资产、5 个尺寸拒绝、Apply 为 512×256；源码探针覆盖 Revert 等操作。作者报告中的 slot 10 是预览视口 ID，不代表运行纹理槽位。 |
| CRTU-03 | 绑定、清除、移除各 1 事务，拒绝与取消各 0；双分辨率监控矩形均为 200×200，像素探针扫描污染色计数为 0（无头断言通过）。 |
| CRTU-04 | 两种竞争横幅、胜者导航、Pixel Perfect 倍率 3，作者回放通过。 |
| CRTU-05 | 原 Sprite 切片 7、Sliced 保留，解绑／撤销／重做通过；两档三帧 Sprite 恢复区域字节相同。 |
| CRTU-06 | 两档 Play tick 1 为 512×256、slot 5，珊瑚橙与上下蓝色信箱探针通过；原报告对应双端全画幅差为 0。 |
| CRTU-07 | 两档 S2-1 各 5 帧各 1 条反馈告警；S2-2 零新增，黑／白探针通过；无头探针的 WGPU Validation error scope 通过。日志中另有字体及 CameraNotPresented 警告，不能泛称无警告。 |
| CRTU-08 | S2-3／S2-4 两档像素和生命周期断言通过；原报告显示蓝底后恢复黄色与白色。 |
| CRTU-09 | 作者报告非法目标红框及撤销通过；两档 S2-5 Editor 棋盘格像素通过；原 Player 日志均为 MissingRenderTexture、退出 1，原汇总记录 2 次均无 PNG。 |
| CRTU-10 | 绑定事务和 Play 期磁盘／事务保护通过；两档 Stop 首帧 256×256、slot 5、scene_dirty=false，探针检查磁盘字节及槽位。 |
| CRTU-11 | 冻结捕获检查辅助 Pass 先于主 Canvas、附件尺寸及合法生产者步骤回放；三档 1600×900、1024×720、880×640 均为 200 px Inspector、24 控件、0 裁切、0 重叠。非法 Frame Debugger 步号回放无独立实测回执，未判通过。 |
| CRTU-12 | 原 compare.json 的 S1-A、S1-B、S2-1～4 × 1280×720／1024×768 共 12 对均 MAE_RGB=0、MaxChannelDiff=0，低于 0.50／2；比较退出 0。原图和比较脚本已清理，现仅可复核报告，不能独立复算。新探针临时工程及 PNG 尚存，清理动作被执行策略拒绝，故零残留未通过。 |

作者报告 `reports/fixed/authoring-report.json`、Editor 和 Player 日志均在上述原件根目录。合法及非法资产操作由作者回放的拒绝和取消事务断言覆盖；不要将其等同于非法 Frame Debugger 步号回放。原报告和重跑均为同候选，未重新构建或重跑 Player；真实跨面板拖拽手感按规格归独立桌面验收。

