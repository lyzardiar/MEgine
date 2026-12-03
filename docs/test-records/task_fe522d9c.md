# task_fe522d9c · 等距 Tilemap 编辑器合入

## 变更范围

- `crates/me-editor/src/{canvas_menus,menu_engine,controls,inspector_tilemap}.rs`、`inspector_tilemap/grid.rs` 与 `tile_palette{,_ui,_topology,_assets}.rs` 接通矩形和等距创建、目标层徽章、窄栏布局与 Grid 编辑。新建等距默认 `[1.0, 0.5]`，追加层沿用现有 Grid。布局切换与尺寸修改各走独立场景事务，保留格槽与瓦片引用。
- `crates/me-editor/src/tile_brush{,_toolbar,_overlay}.rs` 接通菱形网格、8 px LOD、Paint／Erase／Pick／Box Fill。高立面预览复用 `crates/me-render/src/tilemap/{bands,pass}.rs` 的画家序，取样使用目标层地面格。
- `crates/me-scene/src/{tilemap_transaction,transaction,canvas_transaction,prefab_transaction}.rs` 及 `transaction/dry_run.rs` 接通创建、拓扑、撤销与 Prefab 覆盖。
- `crates/me-editor/src/headless_canvas/tilemap_verification.rs` 及 `tilemap/topologies{.rs,/ui.rs,/spatial.rs,/frames.rs}` 支持真实编辑器输入回放、场景保存与 Editor Game 离屏取证。
- 四个子单已合入。`65d2d80` 纳入 `rewrite/v2@027a58a`，解决 `controls.rs` 的菜单冲突，同时保留 Grid 布局下拉与区域定向力组件菜单。`git merge-tree --write-tree HEAD origin/rewrite/v2` 退出 `0`。

## 定向检查

- 合并提交门禁通过，架构检查扫描 25 个 crate，有 37 条文件行数软警告，Frost 侧车检查扫描 77 项、错误 0。`git diff --cached --check` 退出 `0`。
- 复用子单回执。创建／追加与 Inspector、Palette 共 3 项定向编辑器测试通过，场景事务与 Prefab 覆盖共 5 项通过，Scene 画笔定向测试早期版本共 13 项通过。具体运行范围见 `docs/test-records/subtask_2823503b.md` 和 `docs/test-records/subtask_1e56e10c.md`。

```powershell
$out = 'tmp/docs-artifacts/testing-batches/tilemap-topologies/task_fe522d9c/debug-r2'
cargo run -q -p me-editor -- --nographics --verify-tilemap-topologies $out --tilemap-topologies-fixture ../task_7032225a/assets/tilemap-topologies
```

- 从任务根目录运行，输出指定为新的空目录。首轮使用同级 `debug-r1`，退出 `1`。三档窄栏均检出 `TilemapEnabledToggle` 命中宽度 16 px，已将窄栏控件尺寸改为 20 × 20 px。首轮也复现表 C 的 C1-16 像素差异。
- 第二轮完成 Debug 编译和离屏运行，A1、Scene、UI、表 B 共 4 个阶段通过。创建菜单和 Grid Inspector 通过。`1600×900`、`1024×720`、`880×640` 三档 200 px Inspector 和 Palette 均通过控件命中、布局、键盘焦点隔离和 Box Fill 单次撤销。
- A1 的 13 个点在本地和 TRS 下均通过。Scene 投影短轴 7.75 px 隐藏细格线，8.25 px 显示细格线，两档均保留块线。共享斜边唯一高亮 `(0,0)`，高立面按地面格 `(1,2)` 取样。
- 表 B 实测单笔 34 格／4 块，撤销后 0 块，重做恢复 34 格／4 块，擦除端点后 33 格／3 块。Esc 和重复擦空的历史增量均为 0，场景保持干净。RON 和二进制逐格重开、二次保存 SHA-256 和 `.meta` 字节检查均通过。
- 第二轮 Editor Game 生成 5 张 `320×180` 帧，18 个像素断言通过 17 个。`far`、`north`、`corner` 相机移动均上传 0 块。仅 C1-16 失败，进程退出 `1`。本地报告 `$out/isometric-report.json` 的 SHA-256 为 `51b8775bcbeea045cb2d5a114deb9300603451e41f161fb20133cf72e7b6ab11`，日志为同级 `debug-r2.log`。

## 批次交接

- 表 C 的 C1-16 仍需核对夹具投影与采样点。相机在 `(0,15.5)` 时，`corner.png` 的 `(168,90)` 实测 `#00FFFFFF`，规格要求 `#FF8800FF`。夹具将青色高立面放在 `(15,15)`（格心世界 X 为 0），琥珀色高立面放在 `(15,16)`（格心世界 X 为 −1）。同一帧的 `(136,86)` 实测为琥珀色，仅用于定位偏差。请制作人安排夹具和渲染责任方按上面的命令联查。
- `task_a866d6c9` 在冻结共享候选上运行 Editor／Player 源图、Cook 图集、缺页回退、碰撞和历史矩形回归。夹具及双端对账脚本来自 `task_7032225a`，本次使用其 `2789d62` 快照作为外部夹具。
- `task_dd037697` 复核正常与 200 px 窄栏的实机视觉表现。
