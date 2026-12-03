# task_de5ac539 · 等距 Tilemap Release Editor 定向补验

## 冻结候选

- 工程主干 `origin/rewrite/v2` 为 `00aa3f882da94be1d944d0ee415475b5dbbf3565`，包含修复 `953710b3680d1d34a6bda078173508f3efd439ac`，二者源码树同为 `23db037e0c0a4a08939158a81b2a34b090fc6a8e`。`Cargo.lock` SHA-256 为 `c71a8f58819b61df03a353ab898a53b3e68bd6253bb62f9e27e40866d8d34fb1`。
- 共享目录未命中该源码树的 Windows x64 Release 候选。在任务工作树使用受管 Cargo 和共享 `G:/work/github/MEgine/target` 增量构建 Editor。构建退出 `0`，耗时 6 分 41 秒，日志含一条 `polygon_vertices.rs` 未读字段警告。
- `G:/work/github/MEgine/tmp/shared-release-candidates/00aa3f8/candidate.json` SHA-256 为 `d59337f43723166fd9db9b01841c55b672685ab58281cc9f7b08780a70d50521`。同目录 `me-editor.exe` SHA-256 为 `972dae47d0c94fae87151c6c3a7c1b4cfa2c6c7360f0767ddd129caa7c5ffd67`，大小 90,024,448 字节。已检查 PE x64 架构及内嵌 Build ID，Build ID 与完整候选提交一致。两条探针各自核验了同一个冻结二进制的 SHA-256。

## 命令与实测

在候选源码工作树运行。`$run` 为下列日志、报告、输入记录和原帧的根目录。

```powershell
$env:MENGINE_BUILD_ID = (git rev-parse HEAD).Trim()
cargo build --release --locked --message-format=short -p me-editor
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/00aa3f8/me-editor.exe'
$run = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/tilemap-topologies/task_de5ac539/00aa3f8'
$fixture = (Resolve-Path assets/tilemap-topologies).Path
& $editor --nographics --verify-tilemap-topologies "$run/ui" --tilemap-topologies-fixture $fixture --tilemap-topologies-probe ui
& $editor --nographics --verify-tilemap-topologies "$run/tall-brush" --tilemap-topologies-fixture $fixture --tilemap-topologies-probe tall-brush
```

| 命令 | 退出码 | 实测 |
| --- | --- | --- |
| 构建 Editor | `0` | `build.log`、`build.exit` |
| `ui` | `0` | 6 个子用例通过。880 × 640、双 200 px 侧栏时，472 px Scene 行折叠成 `Tile Brush ▾`，菜单四项均可命中。实点 Erase、Paint 后菜单收起，首次按下即开始绘制 `(-1,-1)`，释放只提交目标格和一条撤销事务。1600 × 900、双 320 px 侧栏时，952 px Scene 行使用平铺按钮，首次按下同样起笔。侧栏控件几何与键盘焦点隔离通过。日志 `ui.log`、`ui.exit`，报告 `ui/isometric-report.json` SHA-256 `eb428b8078b201b39daa8ee62c12c00327ef025c4646218d4fe911b37fc4fa38`。 |
| `tall-brush` | `0` | 1024 × 720、目标格 `(-4,4)`。Paint 底边与地面底边对齐，顶部测到 8 次虚线与间隔切换。Erase 悬停保留瓦片及历史状态，柱体内部 2,916 px 与提交擦除后逐像素一致。日志 `tall-brush.log`、`tall-brush.exit`，报告 `tall-brush/isometric-report.json` SHA-256 `289abad3dfd4562f711e7f498270945312bcfd241a13a4310b36760987e02e2d`。 |

两条探针均在 AMD Radeon RX 6800 XT / Vulkan 离屏运行，报告的 `failures` 均为空。系统 `mstmc.ttf` 解析警告未影响探针退出状态。

## 原帧与输入交接

| 相对 `$run` 路径 | 供视觉复审核对的内容 |
| --- | --- |
| `ui/events/ui-880x640/` | `input.tsv`、`layer.png`、`brush-menu.png`、`brush-first-stroke.png`。输入记录含菜单选项命中、Erase 与 Paint 点击及首次按下和释放。 |
| `ui/events/ui-normal-1600x900/` | `input.tsv`、`layer.png`、`brush-first-stroke.png`，核对平铺工具和起笔。 |
| `tall-brush/events/tall-brush/` | `input.tsv`、`empty.png`、`paint-preview.png`、`paint-committed.png`、`erase-preview.png`、`erase-committed.png`。Paint、Erase 原帧 SHA-256 分别为 `fa0761818bc8e8c98281113bc5035b62a08c9d55afba8e7e57cff24a68830b19`、`36332daa2585189518da52789b1c8749ae107d2369adc8cb030e71cc097227b9`。 |

旧 `9b60022` GT-13 失败原帧保留在 `G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/tilemap-topologies/task_a866d6c9/9b60022/ui/events/ui-880x640/stroke.png`，已核对 SHA-256 `ab3afe968c09ede557822c839f52d4bd45faeeff0b6108a02103307444377ba5`。

## 回归证据与待复审范围

- 核对了 `docs/designs/tilemap-grid-topologies-ue.md` 的 GT-13、GT-09，及 `docs/test-records/task_22bf8fcd.md` 的 r3 回执。`953710b` 的功能变更限于 Editor Scene 笔刷折叠，另三处源码为定向探针及其入口。本单覆盖 GT-09 此次要求的高立面 Paint／Erase 部分。
- 对照 `9b60022..00aa3f8`，Tilemap 夹具、Player／CLI、GPU Tilemap 路径及回归脚本无变化。同期集成的 3D 粒子改动涉及 Editor 共用输入和合成、渲染捕获的深度纹理用法和场景事务的粒子分支。本单的 Tilemap 定向运行已覆盖当前 Editor 的相关输入与离屏路径，沿用 `docs/test-records/task_a866d6c9.md` 的历史等距双端像素对账（`72f9c2c`，15 次 RGBA 零差异）、矩形回归（`9b60022`，26/26）和坡面／诊断证据（`9b60022`）。历史用例未在 `00aa3f8` 重跑。
- 自动定向复验通过，交 `task_dd037697` 用同一冻结 Editor、输入记录与原帧完成视觉复审。回放覆盖固定停靠布局与 1.0 DPI，多屏 DPI 拖窗沿用既有批次范围。
