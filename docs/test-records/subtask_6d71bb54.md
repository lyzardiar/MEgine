# subtask_6d71bb54 · Prefab 单层嵌套场景 Inspector

- 变更路径为 `crates/me-editor/src/inspector_prefab*.rs`、`prefab_ops.rs`、`prefab_apply.rs`、`prefab_input.rs`、`controls.rs`、`gizmo_drag.rs`、`rect_tool.rs`。场景面板通过位置 ID 区分同 C 的位置，父、子资产选择进入 Project Inspector。局部还原走既有场景事务，Apply 复用 P/C 依赖快照、同源写锁和刷新恢复。
- `git diff --check` 退出 0。对 11 个改动 Rust 文件逐个执行 `rustfmt --edition 2024 --emit stdout --config skip_children=true <path>`，语法解析均退出 0。
- `python -B scripts/generate-prefab-nested-fixture.py --check` 退出 0。四组资产及侧车、初态 G/R/Y/R、采样坐标、成员 ID、覆盖和引用与夹具真值一致。
- 200 px 无头定向用例使用临时项目，位置为 `tmp/docs-artifacts/prefab-ui-<pid>-<序号>`，由用例清理。本次命令在共享构建队列排队，编译前撤出并留待合并批次复验。受管命令退出 1，未产生测试结果或运行产物。复验命令如下。

  ```powershell
  $env:CARGO_TARGET_DIR = 'G:\work\github\MEgine\target'
  cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- prefab_nested_scene --test-threads=1
  ```

- 批次待验为 PN-02～04 的完整交互回放，含越界引用、逐类坏源和同 GUID 移动恢复，以及 PN-07 常规宽度与 200 px 的离屏视觉记录。当前工作区未生成发行候选和抓帧。
