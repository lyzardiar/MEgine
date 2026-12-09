# subtask_4c8a1079：RI-06 旧 Canvas 与 Render Texture

结论：候选定向真值和 RT 探针通过；指定父提交的冻结基线零差与候选级 RT 输入隔离尚未证明，RI-06 不可判定整体通过。未发现可定位的产品代码缺陷。

候选 `dd83e6e75e0274277c3a730a3c8a313e1b3085e7`，Windows x86_64 Release，清单 `G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/candidate.json` SHA-256 `fbb2dd88c10c0031c8c169dcfe5ab18f5718fcd99fa397853486aa5ead2dd6f5`。Editor、Player、CLI 文件指纹与清单一致。证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/legacy/`。

- `crew-build -- python scripts/replay-canvas-image-gradient.py --candidate dd83e6e75e0274277c3a730a3c8a313e1b3085e7 --editor G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-player.exe --cli G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-cli.exe --case opaque --case hard-clip --case soft-clip --case hit-clip --case hit-zero --case legacy-ron --case legacy-bin --route editor-game --route player-source --output-root G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/legacy --run-id image`：退出 0，14/14 通过。含普通 Image、硬软裁剪、Alpha／裁剪命中及历史 RON／二进制。报告 `dd83e6e/image/replay-report.json` SHA-256 `05ae6676e13414b6d066a1be34b6e89506a9ad5db1048881bd48c36a553bcc6e`。
- 同命令将 case 替换为 `--case coordinates --case coordinates-control --case hit-mask`、run-id 替换为 `sliced`：退出 0，6/6 通过，含九宫格和遮罩命中。报告 `dd83e6e/sliced/replay-report.json` SHA-256 `c77618807c61f5c3aa77ad6161c9b28d6df85dd7b0e262cf55fd580798e738b1`。
- `G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/me-editor.exe --nographics --verify-camera-render-texture G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/legacy/rt`：退出 0。两分辨率下首帧、空闲透明、同帧 Resize、反馈截断和恢复、主辅相机画面及生命周期内置断言通过。日志 `rt.log` SHA-256 `8d6758c4c833212e04eb b5638fe a06787ddba42c88de419ee8c32a68b0e10e49`（去除空格）。
- `cargo test -q -p me-ui-bridge --lib camera_stack_canvas_keeps_world_ownership_and_single_keyboard_focus_with_auxiliary_isolation`：退出 0，1 通过；这是当前工作树源码单测，不是冻结候选运行时输入回放。首次加 `--exact` 退出 0 但选中 0 项，不计通过。

缺口：要求的基线来源为实现前父提交 `53c65b53e5cb7c3716f0e2b9af81339ecf704370`，本机 Git 对象存在，但共享候选目录未找到该提交的冻结可执行文件或指纹，未做零差对照。RT 探针未注入离屏指针输入；单测覆盖辅助相机切换后的焦点、捕获取消和命中，但不能替代候选端到端输入隔离。须补冻指定基线并对相同夹具逐像素及命中事件对比，并补候选级输入回放。
