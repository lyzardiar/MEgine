# subtask_40d0cce0 · Canvas Scrollbar 归档夹具与 SB-05／SB-08

## 变更路径与范围

- `assets/canvas-scrollbar/meproject.ron` 将同一场景设为 Editor／Player 验收项目的入口。
- `assets/canvas-scrollbar/assets/scenes/Main.mscene.ron` 对齐 [规格 §5](../designs/canvas-scrollbar.md#5-共用夹具及真值) 的 400×300、1× ScreenSpaceOverlay 场景。目标 `20`、视口 `21`、内容 `22`、横轨 `30`／手柄 `31`、纵轨 `40`／手柄 `41`。平坦区域用无纹理颜色，视口矩形裁剪，内容角标用于观察位移。
- `assets/canvas-scrollbar/assets/scenes/Legacy39.mscene.ron` 保留同一套 Canvas 与 ScrollRect 作者数据，移除轨道和手柄实体，无 `ui_scrollbar` 字段。旧二进制路径为 `assets/canvas-scrollbar/assets/scenes/Legacy39.mscene.bin`。
- `crates/me-scene/tests/canvas_scrollbar_archive.rs` 定向验证旧档字节不变、原 ScrollRect 保留、新 RON／bin 与 Prefab 往返、Play 快照与事务历史恢复、同名新实体不误绑、Missing 保存重开、Undo／Redo 复原或再断链、同场景／跨场景子树引用。测试临时目录位于 `tmp/docs-artifacts/canvas-scrollbar-archive-*`，正常退出时清理。

## MSCENE39 来源与复现

来源提交 `8bd5bfafc1beea0fc600f1125ea9a107eb58d207`。在该基线的托管工作目录中，从 PowerShell 调用本任务夹具中的生成入口。默认将二进制和 sidecar 输出到脚本旁的 `assets/scenes/`。通过 `-FixtureDirectory` 可指定另一处含有同名旧 RON 的目录。

```powershell
& '<候选工作目录>/assets/canvas-scrollbar/encode-legacy39.ps1'
```

入口校验基线提交，临时写入集成测试，执行 `cargo test -q -p me-scene --test canvas_scrollbar_baseline_encode`。测试调用基线的 `load_scene_ron` 与 `save_scene_bin`，校验 `MSCENE39` 头，最后输出 SHA-256。

## 校验与待测

- `rustfmt --check --edition 2024 --config max_width=160,use_small_heuristics=Max crates/me-scene/tests/canvas_scrollbar_archive.rs` 退出码 0。
- `git diff --cached --check` 和 `npm run check:asset-meta` 退出码 0。独立静态核对确认 6 个公共实体相同，两条滚动条只出现在新场景，场景 sidecar 的 GUID 非零且互异。
- 本轮的基线编码命令在共享队列排队期间终止，返回码 1，未生成二进制。本交付提供固定基线的可复现生成入口。先生成旧档至上述路径，再在父分支合流后执行 `cargo test -q -p me-scene --test canvas_scrollbar_archive`。本任务基线尚无 Scrollbar 模型和绑定槽，六个定向用例待合流运行。
- 双端 QA 按规格 §6 使用上述场景路径，传入 400×300、DPI 与 Game 渲染倍率 1。运行时捕获取消、语义、事件账本、旧 ScrollRect 滚轮与拖动及 Slider／Dropdown 回归留给同提交离屏验收。
