# task_a7a77bce 表面效应器双端验收

候选：`71bcbdde3b31c468c9f19034010b547403ce791a`，Windows x64 Release。开工时 `origin/rewrite/v2` 为 `dff1be3d46c21e042c8cf94fb0b6a47567439b45`；候选与其有 3 个 Canvas EventTrigger 编辑器文件差异。交接中的 `G:/work/github/MEgine/tmp/shared-release-candidates/e3eab38/candidate.json` 不存在；候选的源码也与开工主干不同，因此未冒称复用。`CARGO_TARGET_DIR=G:/work/github/MEgine/target` 下执行 `crew-build -- cargo build --release -p me-editor -p me-player -p me-cli --message-format=short`，退出 0。冻结路径 `G:/work/github/MEgine/tmp/shared-release-candidates/71bcbdde/task_a7a77bce/`，清单 SHA-256 `529c5c5e0db42fced3b3c995e34d0120dee48433a7c00efbbe181ed974ba0757`。

- Editor SHA-256 `dfc0896e78b5dc45bd445567d28e9b55efecdd96556267c35a3030f61fa471ff`
- Player SHA-256 `3684308dbc53711a1ae1e58a42fcc4387ac1e7fbece2a0ee7de554a31cc4e1b1`
- CLI SHA-256 `03ce10e63f26f8d17b8e37ab3c2f3874fdb744f2a3e1fdc5afe3df42c4566ef6`

证据根目录 `tmp/docs-artifacts/task_a7a77bce/`，下列命令中的可执行文件均取冻结路径。

- 生产 Cook：`crew-build -- <me-cli.exe> build assets/physics-2d-surface-effector --target windows --out tmp/docs-artifacts/task_a7a77bce/cooked`，退出 0，见 `cook.log`；包内 Player SHA-256 与冻结 Player 一致。
- Editor：`<me-editor.exe> --nographics --verify-surface-effector-2d tmp/docs-artifacts/task_a7a77bce/editor.json --surface-effector-project assets/physics-2d-surface-effector`，退出 0。
- Player：`<me-player.exe> --nographics --verify-surface-effector-2d tmp/docs-artifacts/task_a7a77bce/player.json --surface-effector-project tmp/docs-artifacts/task_a7a77bce/cooked`，退出 0。
- `python scripts/verify-surface-effector-2d.py --editor tmp/docs-artifacts/task_a7a77bce/editor.json --player tmp/docs-artifacts/task_a7a77bce/player.json`，退出 0：SFE-01～07 两端各 26 个变体的独立真值及每固定步对比通过，见 `compare.log`。
- 原帧：`<me-editor.exe> --capture-editor tmp/docs-artifacts/task_a7a77bce/editor-platform.png --mscene assets/physics-2d-surface-effector/assets/scenes/Main.mscene.ron --select Platform`，退出 0；SHA-256 `676e1f2bf8be07a5fbf8a66b655e4572fdf29834320c380f25489bc11d94ff53`。另用临时 `positive.mscene.ron` 将速度改为 1.2 抓取 `editor-positive.png`，退出 0，SHA-256 `44f86ffedaa6ff2e7344d66cc9dbd0129494e6735baeed61a6797edb8e930db6`。两帧显示 Inspector；Scene 方向预览仍需补充有效状态核验。

待验证：SFE-08 当前候选 2D 物理定向跨包回归；SFE-09 本候选旧档与事务复验；SFE-10 Game／Player 同态 RGBA 差异和方向预览。上游 `docs/test-records/task_d11feff4.md` 有旧提交的归档和事务通过记录，不能视作本候选复验。定向 `cargo test -q -p me-physics surface_effector --message-format=short` 在共享队列等待，未进入测试，等待后主动中断，外层退出 1，日志 `physics-test.log`。
