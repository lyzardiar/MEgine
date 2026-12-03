# task_02d7c85b · P3D-06 空路径离屏取证

依据 `docs/designs/particles-3d-cpu-billboard.md` 的 P3D-06。平台已合入 Editor Game 事件入口 `76113a86bf03f0ad4effd83a6298b1e9d429cd6e` 和共用提交记录 `cbaac402c2e4a24d71e1a32b9641034b14acfa5b`。

- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe{.rs,/frame_events.rs}` 复用 Game Play、同一画布及相机栈。F0 为 Play 初始化完成时，之后按 1/60 秒推进。各采样帧在 320×180 下输出独立 RON。入口拒绝覆盖同名报告。
- `crates/me-gpu/src/{draw_truncate,lib,ordered_quad,projected_quad}.rs`、`crates/me-gpu/src/ordered_quad/stream.rs` 和 `crates/me-render/src/{particle_2d_frame,frame_debugger}.rs`、`crates/me-render/src/frame_debugger/ordered.rs` 在实际 draw 的实例区间记录 `particle_2d_order`。记录包含发射器实体、出生序号、排序键、可选 Flipbook 槽和相应 `event_id`。原始实体位用于宿主内定位，双端对账使用夹具稳定的层级先序号。
- `scripts/verify-p3d06-submissions.py` 驱动双端固定步，检查场景字节、采样配置、有序 draw 区间、粒子数及提交顺序，拒绝含 3D 粒子段的报告。提供两对程序时，按宿主对比两次构建的绘制段、事件及实例范围。原始编码耗时和进程内实体号保留在证据中，对账忽略两者的跨进程波动。

## 本次定向检查

验证源码为合流提交 `c9107e6a643ee906fd22c7de0c0bcce9f134d2b6`，复用共享 `target/` 的 Debug 构建。工作目录为本任务托管检出。以下运行退出码均为 `0`。每次复跑使用新产物目录。

```powershell
$root = 'G:/work/github/MEgine/tmp/docs-artifacts/task_02d7c85b'
cargo build -q -p me-editor -p me-player --message-format=short
crew-build -- python -B scripts/verify-p3d06-submissions.py --project . --output "$root/debug-2" --candidate "$env:CARGO_TARGET_DIR/debug/me-editor.exe" "$env:CARGO_TARGET_DIR/debug/me-player.exe"
```

14 次无窗口子进程均退出 `0`，双端各 9 个帧点使用 AMD Radeon RX 6800 XT、Vulkan、Rgba8UnormSrgb、320×180。全部帧未发现 3D 粒子段，各粒子关联到实际 draw 的单实例区间。两端粒子数和顺序一致。

`python -B scripts/test-particles-3d-audit.py` 通过既有审计单测 5 项，退出 `0`。两份子单合流差异的 `git diff --check` 退出 `0`。

| 帧点 | 每端绘制段 / 事件 | 每端 2D 粒子提交 |
| --- | ---: | ---: |
| Main F0／F1／F3 | 1/1、2/2、2/2 | 0、3、4 |
| Blend F1 | 2/3 | 4 |
| Sort F0／F2 | 1/1、2/2 | 0、4 |
| CapacityPhase F2 | 2/2 | 8 |
| Physics 3D Main F0／F60 | 16/88、16/88 | 0、0 |

Sort F2 的两个发射器有相同的排序层、层内顺序和世界 Z。Oldest 先于 Youngest，层级先序键为 `1,2`，实际出生序号分别为 `0,1` 和 `1,0`。CapacityPhase F2 的四个发射器在两端依次提交 Flipbook 槽 `[0,1]`、`[1,1]`、`[1,0]`、`[0,1]`。

| `$root` 下证据或当前 Debug 程序 | SHA-256 |
| --- | --- |
| `debug-2/summary.json`，全部命令、退出码、场景与原始报告指纹 | `ee63e45e387f44c49945c833af72a7549a0677f80c28a5ee5244747375e38944` |
| `debug-2/candidate/sort/editor/F2/report.ron` | `498e9dbec9a3801c5ca73276ee9e89c33f7068e8084802edc0e59b450d9ffa30` |
| `debug-2/candidate/sort/player-F2/report.ron` | `7d41095ed05cb245f3f896d470976d31a10657dfba0684eedf35b989e8c5971b` |
| `debug-build.log` | `3cb5297ae41ecfc6c9896a8ef521b771911d54e8e1a98d22fc6a31dc57c494b0` |
| `source-parity.txt` | `cc88ca40f00998f6ce6c1da7ccfb5a3b2159b94e72aa23f53ac896136cf6d806` |
| `target/debug/me-editor.exe` | `174d567d286753b27d2e7851a3fe29bae1090ababd0937b4ee68e4e4170a6eb6` |
| `target/debug/me-player.exe` | `b8388ac758ce391c8a7da5eac3933fb8f8c38ab414f0ef15cd09eb3b9c5e987b` |

## 冻结候选交接

功能前为 `7355b4abb6f7e4d48caa8962a43c1716474f33a6`，候选为 `9f338fea88f18520c13092c9d43c9f2fcd86aa80`。上表源码核对按下列命令完成。每个版本的两组诊断源码 preimage 均相同，夹具树完全一致，5 次 `git diff --quiet` 均退出 `0`。

```powershell
foreach ($source in '7355b4a','9f338fe') {
    foreach ($diag in '76113a8','cbaac40') {
        $paths = @(git diff-tree --no-commit-id --name-only -r $diag -- crates)
        git diff --quiet $source "$diag^" -- $paths
        Write-Output "$source $diag source preimages: exit=$LASTEXITCODE paths=$($paths.Count)"
    }
}
git diff --quiet 7355b4a 9f338fe -- assets/particles-2d assets/particles-2d-flipbook assets/physics-3d-events-layers meproject.ron
Write-Output "fixture trees: exit=$LASTEXITCODE"
```

待 QA 在各自的托管检出中仅纳入 `76113a8`、`cbaac40`，通过 `candidate-validation` 生成两个独立的诊断冻结版本。使用诊断版的完整提交、源码树和二进制 SHA-256 标识取证，保留原冻结 Release 清单用于生产像素证据。QA 在含对账脚本的任务检出中执行以下命令，`$baseline` 和 `$candidate` 指向对应诊断版的冻结目录，`$project` 指向两端共用的同一夹具项目。

```powershell
crew-build -- python -B scripts/verify-p3d06-submissions.py --project $project --output "$root/frozen" --baseline "$baseline/me-editor.exe" "$baseline/me-player.exe" --candidate "$candidate/me-editor.exe" "$candidate/me-player.exe"
```

既有生产像素证据位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_7f6f6a1a/9f338fe/`。复核 `cross-review/p3d-06-editor-pixels.json` 的 7 项和 `p3d-06/candidate-player/pixel-diff.json` 的 6 项均为零差异像素。两份 SHA-256 分别为 `f5556536c1fd0ffb05431e3961565df44d5ac498379d3d3dfd85a3dbdf83d758` 和 `09c14813705592f55f7ccc44296a66bdddac2162b6ef5902c873551c39d47b68`。本次实跑使用合流 Debug 程序，两个指定历史源码的诊断 Release 对账仍待该批完成。
