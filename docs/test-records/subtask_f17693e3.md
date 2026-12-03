# subtask_f17693e3 · AF-04 冻结候选离屏证据

## 候选与范围

冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/a0bd5b8/candidate.json`：提交 `a0bd5b8f71d9b4b527266d8ebc8c18cc114dd0b9`，Windows x64 MSVC Release。清单、Editor、Player 的 SHA-256 分别为 `734e5c83797928e2313377d0f027a0f7ff61aa18a4e75a01817542cfebd7a655`、`ee8deee454142ccd8e4ce9c6fc1f32bad024c1a07736818dc42b1d146bd45b07`、`e533ae89624398c1eb60605240f7319d429f83dc9afb0d7d10f1e9a1c4076b89`；本次核对一致。未找到 task_27c72ae8 的共用证据目录或记录。

## 本次离屏命令

工作目录为本任务工作树，`$out = 'G:/work/github/MEgine/tmp/docs-artifacts/subtask_f17693e3'`，`$rel = 'G:/work/github/MEgine/tmp/shared-release-candidates/a0bd5b8'`：

```powershell
& "$rel/me-editor.exe" --capture-editor "$out/editor-scene.png" --mscene 'assets/physics-2d-area-force/assets/scenes/Main.mscene.ron' --select 'Directional Sensor' --width 1600 --height 900 --dpi-scale 1
& "$rel/me-editor.exe" --capture-editor "$out/editor-game.png" --mscene 'assets/physics-2d-area-force/assets/scenes/Main.mscene.ron' --select 'Directional Sensor' --game-tab --width 1600 --height 900 --dpi-scale 1
& "$rel/me-player.exe" --project 'assets/physics-2d-area-force' --scene 'assets/scenes/Main.mscene.ron' --width 1280 --height 720 --frames 0 --headless-capture "$out/player.png"
```

三项退出码均为 0。Editor 为 1600×900、DPI 比例 1；Player 为 1280×720。原图与日志均位于上述 `$out`，缩小审阅图也在同目录。Scene 画面选中 Directional Sensor，显示 60 N、90°、Ready 状态、青色箭头和 Sensor 虚线；停靠 Game 画面可见场景内容，箭头及 Sensor 线框隐藏。Player 日志报告 `draws=0`，该空渲染帧无法证明有可见场景内容时隐藏正确，须用有可见内容的 Player 夹具复测。

## 逐项结论和缺口

- Inspector 300/280/200 逻辑 px 布局、200 px 正逆 Tab、Layer 31、取消回焦、Apply 单事务：复用 `subtask_5ce8ba39.md` 的无窗口 UI 树测试 3 通过、0 失败；不是冻结二进制的键盘实测或三档抓帧。本次截图仅默认宽度、DPI 1。
- 九种状态及优先级：同一记录的 `af04_status_priority` 覆盖；本次冻结画面仅核验 Ready。停力灰色虚线及失效时箭头隐藏尚无冻结件逐态画面。
- Scene 两组锚点、36 逻辑 px、虚线及两档相机距离：复用 `subtask_05b30800.md` 的 5 通过、0 失败无窗口树测试，900×600 逻辑视口；四组锚点/尖端坐标见该记录。尚无冻结二进制两夹具及缩放截图。
- 取消选择、Gizmos 关闭、Scene 3D、Game 最大化：复用同一无窗口树测试的隐藏断言；本次冻结画面仅覆盖停靠 Game。Player 有效场景隐藏尚未证明。
- 作者操作及旧档：复用 `task_bf15c973.md` 中冻结件退出码 0 的作者事务、旧档及双端对账记录；旧 RON 固定步补充见后续对应记录。
- 本工作树相关 Inspector 与 wireframe 源码相对候选 `a0bd5b8` 执行 `git diff --quiet a0bd5b8 -- crates/me-editor/src/physics_2d/area_force crates/me-editor/src/physics_2d/wireframe.rs crates/me-editor/src/physics_2d/wireframe_area_tests.rs` 退出 0。此次 `cargo test -q -p me-editor physics_2d::wireframe -- --nocapture` 在受管队列等待后中止，未运行；其后的 Inspector 复跑未开始，不计为通过。

## 可定位缺口

冻结 Editor 抓帧参数入口 `crates/me-editor/src/headless.rs:27` 使用固定布局和预设场景，现有参数没有用于构造两锚点、修改力状态、切换 Gizmos、窄栏交互和键盘事件的 AF-04 专用回放；参数入口见同文件 298–328 行。应补充离屏回放探针后按规格重跑以上缺口。Player 的最小复现为上方第三条命令及 `player.log` 中 `draws=0`，须先确保夹具可渲染再断言线框隐藏；本记录不将该现象认定为功能缺陷。
