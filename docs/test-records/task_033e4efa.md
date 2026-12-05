# task_033e4efa · VC-05 Inspector 共享 Release 定向补验

**结论**　通过。Inspector 无头回放 79/79 步，生成 79 张原始 PNG。VC-05 存档链的 Editor 和 Player 各运行一次，均退出 0。仅新增本分片记录，业务源码保持原样。

## 候选与构建

依据 `docs/designs/camera-virtual-2d-ue.md` §1–4 和 `1bd902b:docs/test-records/task_fba18cd8.md`。项目集成主干 `origin/rewrite/v2` 与构建工作树均为 `26904f00cea05dfe920d471466dda03d059d6fae`，已合入 `3dfdaad24199db392b90c647822174705fb6f83b`。远端默认分支 `main` 仍指向初始提交 `35136de`。旧候选 `c85ba26` 的锁文件指纹一致，但 Inspector、无头宿主和回放驱动源码已变。盘点共享清单未找到含修复的匹配候选，因此用共享 `target/` 增量构建一次。

候选目录为 `G:/work/github/MEgine/tmp/shared-release-candidates/26904f0/`。目标为原生 `x86_64-pc-windows-msvc` Release，rustc 1.100.1。构建退出 0，Cargo 报告耗时 9m 51s，有 5 条未使用项告警。冻结清单的构建前后源码快照一致，复制前后指纹及二进制内嵌提交 ID 均核验通过。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `a544ad6e787fa732f0a6e4dd58b39df92ce73cd3b4f21150046b62f1436780b0` |
| `me-editor.exe` | `62d3dc3ac7f5098572508794d50a1bdda5778bc5a7c5c17ad157a760467e30d4` |
| `me-player.exe` | `500327b0bb89bcfdff0bf3fea20544d9dff97f89ad9e64f3600d4cf44e3fe390` |
| `Cargo.lock` | `6438a987dfca13b7aabe0214a3cb8574034ee5917209185e3fb4371d118d4f98` |

## 逐项结果

| 检查 | 实测结果 | 检查点 |
| --- | --- | --- |
| 两槽拾取、清除与焦点 | 通过。空槽跳过禁用的 Clear。搜索支持名称与稳定 ID，A/B 分别写入两槽，重复绑定显示只计一次。两次 Clear 都回到本槽引用按钮，拾取器 Esc 回原槽且作者状态不变。正向和反向 Tab 符合回放预期。 | F00–F24 |
| 0／2／4 步取景与预览 Esc | 通过。首次展开同帧焦点为 From，完整显示 0/4 的读数和画面。0／2／4 步读数分别为 `(0,0,4)`、`(6,3,6)`、`(12,6,8)`，623×350 画布无裁剪，投影中心标记落在预期采样区。Home 回 0，Esc 收起并回 Preview。场景、脏标记、Undo／Redo 和 Game 输入保持一致。 | F25、F29–F32 |
| 200 逻辑像素窄栏 | 通过。栏宽 200，左右各 8，稳定 ID 单列，拾取及 Clear 热区均至少 24×24。三个读数分行，184×104 取景完整且符合 16:9 的像素取整。人工抽看 F25／F70 的缩小裁图，与逐帧记录一致。 | F69–F70 |
| 优先级事务 | 通过。B 从 0 改 11 仅新增一笔，编辑目的变 B。Undo／Redo 使值 0→11、目的 A→B，保持 2/4 及 `(6,3,6)`。 | F34–F49 |
| 时长事务与 Esc | 通过。4→8 连续拖动松手仅新增一笔，保持 Tick 2，读数变 `(3,1.5,5)`。Undo／Redo 恢复 2/4 与 2/8 各自读数。拖动中 Esc 保持 2/4、作者状态、脏标记、撤销栈和展开状态。 | F50–F54 |
| 端点失格、恢复及后备 | 通过。删除 B 后保留原引用并提示断链，停止取景，焦点从 Tick 转 To。Undo 原位恢复 2/4，Redo 再次断链。同名新实体未重连，两槽失格回 Base。硬切 0/0 取 To 的值，B 和 Base 分别为 `(12,6,8)` 和 `(-8,0,2)`。 | F55–F59、F71–F78 |
| Play／Pause 只读与 Stop | 通过。带时长草稿进 Play 时取消草稿、释放预览并聚焦标题。Play 实点禁用 Clear，Pause 实点禁用 Blend Ticks，作者状态均不变。Pause 保持 0/4，Step 只推进一个固定步至 1/4。Stop 恢复入场场景、脏标记和 Undo 7／Redo 1，预览保持收起。 | F60–F68 |
| 双端存档链 | 通过。同一冻结候选完成保存重开、RON／二进制往返、旧档默认、Prefab／复制重映射及 Player 读取 Editor 存档。 | `archive/run-c955ba3da1fb/` |

## 复现与共享证据

以下命令从同源工作树执行。本地证据根为 `G:/work/github/MEgine/tmp/docs-artifacts/task_033e4efa/`，可供 `task_fba18cd8` 直接走查。冻结脚本调用的 Cargo 命令为 `cargo build --locked --offline --release -p me-editor -p me-player --message-format=short`，构建日志为 `26904f0-build.log`。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/task_033e4efa'
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/26904f0'
crew-build -- pwsh -NoProfile -File "$proof/freeze-26904f0.ps1"
python -B scripts/verify-virtual-camera-2d.py --inspector-only --editor "$candidate/me-editor.exe" --output "$proof/inspector"
python -B scripts/verify-virtual-camera-2d.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --candidate "$candidate/candidate.json" --case VC-05-editor --case VC-05-player --output "$proof/archive"
```

| 相对证据根路径 | 结果或 SHA-256 |
| --- | --- |
| `inspector/run-7355e5a85488/receipt.json` | 驱动／Editor 均退出 0。 `2cb88962b326343e28b34a4fc6c18b1261df3efe0925b596ebaa2d0477fa72b9` |
| `inspector/run-7355e5a85488/VC-05-inspector.json` | 逐步输入。 `bafbe0f2b1b6e9084ca9aec9102e39078d74a51ec5b611d89b2907709069c5e2` |
| `inspector/run-7355e5a85488/inspector.mscene.ron` | 作者夹具。 `d944716dfe198ea3d78fc2841d78a839ba42070f478731042e88f582b52c9cc0` |
| `inspector/run-7355e5a85488/editor/frames.json` | 逐帧结果。 `f498b6b568713eed56352dbb1c725e6b67e967ac1fb21927853fd6839532005e` |
| `inspector/run-7355e5a85488/editor/inspector-{025,029,030,070}.png` | 0／2／4 步和窄栏关键原帧。79 张原帧的各自指纹见专项回执。 |
| `archive/run-c955ba3da1fb/receipt.json` | 驱动、Editor、Player 各退出 0。 `60f937b6dd20f997f8c3f175a8057cbb713c4a178973358d3af8bb8b27a0be08` |
| `archive/run-c955ba3da1fb/fixtures/author-saved.mscene.ron` | 双端共享存档。 `e2a03275cf7658055cde93a364dec416f8936d6289ba837a206eabf09b03d489` |

本单失败项及待测项均为零。结论覆盖 VC-05 无头输入和离屏布局，正式桌面窗口与其它相机批次未纳入本轮。
