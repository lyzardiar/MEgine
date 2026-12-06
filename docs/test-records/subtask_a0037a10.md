# subtask_a0037a10 拖放视觉复验

候选 `6bf8a3eece9a5ed891de11951177e576213c6b72`，Windows Release；Editor SHA-256 `a8f64edd664855a2fb1d142e1de52ab7c5cf250db79659e64fdbe092a19ea97f`，Player `f28a6fcc7df76e2969b1683fa9e26719bba9243c564310c42dda1b5115fd7607`，与 `tmp/shared-release-candidates/6bf8a3e/candidate.json` 一致。验证输入为 `assets/canvas-drag-drop/repros/visual-truth.json` 和回放。原始证据：共享 `G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/visual/`。

执行 `python G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/visual/pixels.py G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/visual G:/work/github/MEgine`，退出 1；52 张 Player 前缀抓帧均退出 0，112 个采样点 98 通过、14 失败，容差每通道 3。每帧完整命令、实际与期望 RGBA 在 `visual/pixels.json`，其 SHA-256 `d3272dced4bd7fc52ee0fc62ceab07e571e53c8468726d9bf48f387b063f2c8b`。脚本改自 `3ab8d0f-control/pixels.py`，候选路径更为 6bf8a3e。各项结果：

- CDDU-01：视觉采样不证明架构门禁、World 或作者色污染；缺证。
- CDDU-02、03：本次未测作者组件操作及诊断，缺证。
- CDDU-04：DD01 10 帧 24 点通过 22 点；720p/540p 第 5 步幽灵边缘实际 `[66,139,225,255]`，期望 `[57,119,191,255]`，失败。点击事件应结合 trace，单靠像素不能证明。
- CDDU-05：DD05 8 帧 24 点通过 14 点；滚动分流和滚轮事件未由本次像素单独证明。
- CDDU-06：DD01 第 5 步及 DD03 第 2 步两档幽灵色均为上述不符；DD05 第 7 步两档各 5 点实际 `[206,152,57,255]`、期望 `[176,130,50,255]`，失败；跨遮罩覆盖点有色且外侧背景点通过，但颜色不通过，零初跳的完整几何仍缺证。
- CDDU-07、08：DD02 12 帧 22 点全部通过，涵盖兄弟/嵌套高亮、拒绝色和模态区域采样；钩子守恒和全部遮挡关系仍须 trace 对账。
- CDDU-09：DD04 14 帧 30 点全部通过，含第 3 步穿透、第 4 步清场、第 9 步源销毁及第 10/11 步背景。像素不证明实体确已删除或事件顺序；上游同候选完整验证器因缺少独立 `ReceiverInvalid` cancel 失败。
- CDDU-10：DD03 8 帧 12 点通过 10 点；第 2 步两档幽灵色失败，其余越界背景点通过。Esc、右键和失焦取消未有本次像素证据。
- CDDU-11：归档及 Stop 不在此次逐帧像素脚本范围，缺证。
- CDDU-12：执行 `G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/me-editor.exe --capture-editor G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/visual/editor-880.png --width 880 --height 640 --mscene assets/canvas-drag-drop/scenes/Main.mscene.ron --select Source_Potion`，退出 0。帧为 880×640，按画面边界粗测 Inspector 从 x≈676 至 879，宽约 204 px，并非指定 200 px；拖放组件在可视区域下方。该帧不能证明拖放控件折行、宽度、裁切和焦点屏蔽，缺精确布局数据。既有 `crates/me-editor/src/headless_canvas/drag_drop.rs:156` 有盒模型断言，但默认验证尺寸为 1280×720，不能替代所需实测。本轮未取得 Editor 双分辨率逐步离屏像素，也未独立重跑完整双端 Trace，缺证。

待修复：幽灵颜色两类偏差先核实参考真值及渲染色域；补充固定候选 Editor 前缀取帧和可设置 880×640/200 px 的组件可视抓帧与逐控件测量，再按失败项复测。此前受管队列等待未执行构建，采样脚本本身不编译或打包，直接运行。
