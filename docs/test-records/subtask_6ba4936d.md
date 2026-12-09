# subtask_6ba4936d 导航界面补验

候选 `a3f0043f1d4c1fae6a7b0faf5dcd56fd67ed25bd`，Windows x64 MSVC Release、默认特性、locked/offline。冻结 Editor `G:/work/github/MEgine/tmp/shared-release-candidates/a3f0043/me-editor.exe` SHA-256 `0f1b71c9c1f8c28bf54e8b7546036640791e8bd94293a4a9ac8c988e36b88e92`；同目录 candidate.json SHA-256 `d009fb263980d95087e48b0ddfc985f2e6c0e47ae3b3491df2a7ee0a6b0a7ac4`，均与 `docs/test-records/task_58e54ca2.md` 的 7f3abf6 回执相符。候选和当前工作树相关探针、面板、操作源码无差异。

实测命令（在本任务工作树）：`G:/work/github/MEgine/tmp/shared-release-candidates/a3f0043/me-editor.exe --nographics --verify-static-navmesh-3d tmp/docs-artifacts/subtask_6ba4936d/editor`，退出 0。原始日志 `tmp/docs-artifacts/subtask_6ba4936d/editor-direct.log`，SHA-256 `41410fb4d9cff0eeede0083c76f1b336cc98ed217197d6c7eb210f7a8002a7cb`；场景和离屏产物在同目录 `editor/`。先经 `crew-build --` 排队未执行，取消；此命令直接运行已冻结二进制，不触发编译链接打包。

- NVU-02：面板入口、字段编辑及 Clear 单事务 Undo/Redo 通过。两个新增按钮未覆盖：`headless_nav3d/replay.rs:43` 未调用 `NavAddSurfaceBtn` / `NavAddAgentBtn`，需增加选择实体、实际点击挂载及撤销重做探针。
- NVU-03：坡度、台阶和超 2048 拦截通过；`NavApplySafeCellBtn` 尚未调用，需断言单击后的体素值、诊断清除与事务。
- NVU-04：失活诊断通过；F-01～F-14 的逐实体卡片未执行。现有探针 `replay.rs:107` 只验证失活；需构造 14 类实体并读取准入及来源诊断，特别是混合网格/碰撞体和非有限变换。
- NVU-06：N1 11.235487 m、N2-A 17.662386 m、N3-A1 7.543395 m、N3-A2 24.563431 m 数值通过；翠绿折线的各工位像素及样式尚未检查。
- NVU-07：N3-B1 InvalidTarget、N3-B2/N4-A Unreachable 的查询与结果卡状态通过；封门 N2-B 代理 F190 Stopped、零速度通过。搜索包络颜色、阻断虚线与各工位视觉样式缺少断言。
- NVU-08：B1/B2 Partial，代理分别停于 x=9.299999/9.3 m，零速度通过；B2 数值弧长断言通过。琥珀实线、止挡柱与绯红虚线未检查。
- NVU-09：静态修改触发陈旧、重烘恢复且 sidecar 字节不变；移动代理不触发陈旧通过。保存重开、相机变动以及 Play/Stop 后注册表状态零误报未独立断言；需增加相应状态探针。

缺陷：`crates/me-editor/src/nav_panel.rs:90` 的 Partial 结果卡只格式化止点与至目标的直线距离，不计算或显示路径弧长；规格 `docs/designs/static-navmesh-3d-ue.md:269` 要求 N4-B2 显示 15.961 m。复现使用上述无头探针的 N4-B2 预览场景；现有 `replay.rs:206` 仅检查标签含 Partial，无法捕获该显示缺陷。需要在结果卡增加路径弧长并用 N4-B2 文本断言复验。

本任务未改业务代码；按钮、F-01～F-14、覆盖层样式和零误报缺口属于现有自动化覆盖不足，不判通过。候选只代表 a3f0043，不能外推其他提交。
