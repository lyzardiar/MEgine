# subtask_9bcdba63 · Canvas Image Alpha 共享夹具与输入真值

`assets/canvas-image-alpha-hit/` 是独立项目。入口清单 `manifest.json` 的 SHA-256 为 `be4b49c9e23da88fe5cce8f6dfa91feebd8b2fdd66f4dcedcb1aae82d3187fd6`。共 7 个用例、46 个场景变体、559 步和 31 对资产／sidecar。源图为 5×5 RGBA8，Point 与 Bilinear 用同一组 Alpha 字节，各有散图和图集资源。两个零 padding 图集各放一张同页右邻不透明图，`(49.75,25)` 探针可检测右边越界采样。

## 回放接口

- 按 `manifest.json` 中的场景变体打开工程、场景和目标尺寸。每个变体从干净的场景和资源快照开始，执行 `setup`，再按同名键读取 `replays/AH-*.events.json` 以及 `replays/AH-*.truth.json`。角色名映射到清单里的场景稳定 ID。
- `press`、`move`、`release` 的 `window_xy` 为实际目标像素，走生产指针路由。其他步骤是宿主动作，修改生产组件或资源后即时重建。带窗口坐标的修改继续检查原指针位置，普通修改检查累计计数和该步专用断言。仅在事件带 `window_xy` 时逐项匹配指针状态。`pressed` 指 Top 的按压外观，`capture` 指本步结束后的持有者。`signals` 为该步的有序路由与派发清单。`clicks` 和 `cancels` 累计，Alpha 和采样阈值容差为 `1e-6`。`alpha: null` 表示该样本未求源 Alpha。模板裁剪、独立贡献和输入焦点按同一帧断言。
- `hide_atlas_page`、`hide_source` 和 `restore_source` 使用隔离工程副本并刷新资产快照。`set_atlas_draw_filter` 只改当前页的绘制滤波，保留源导入滤波。Cook 后验收清单中的源与邻图同页、同 Y 且无间隙。
- AH-01 的 `load_archive_image` 引用 alpha-archive 原有 `image_alpha_hit_v44.{bin,ron}`。优先使用仓库中的原件，亦可按清单中的原始提交和路径读取同一 Git 对象。解码实体 20 的图像组件，保留旧档解出的 `None`，再将组件投放到标准五点探针几何并绑定夹具源图。检查缺字段 RON 和显式 `None` 各自独立的场景面板。
- AH-07 的 Editor 执行 200 px 作者回放并用 `assets/prefabs/AlphaBase.prefab.ron` 建立带覆盖的实例。保存和 Cook 采用运行副本，Player 从 `cook_reopened_scene` 后的成品继续五点输入。画布作者字段与每步焦点、锁定和撤销真值同在 AH-07 回执。

## 快检

- `python scripts/generate-canvas-image-alpha-hit-fixture.py --check` 和 `--stage-check` 退出 0。生成结果、磁盘、Git 暂存区和两份旧档 SHA-256 一致。日志为 `tmp/docs-artifacts/canvas-image-alpha-hit/subtask_9bcdba63/fixture-check.log`，SHA-256 为 `90b337505fb88e4780c3cd81f69c0946d1c4d425654b1f75db62bd72b3b5aca9`。
- Pillow 独立解码 6 张纹理，RGBA8 尺寸与全部 Alpha 行核对通过，退出 0。`npm run check:asset-meta` 退出 0，缺失、未跟踪及错误均为 0。
- 原有 Debug `me-player.exe --project <副本> --scene assets/scenes/<场景>.mscene.ron --nographics --out <产物目录> --frames 1` 对 Overlay、Geometry、ScreenSpaceCamera、WorldSpace、Capture、Authoring 均退出 0。日志位于 `tmp/docs-artifacts/canvas-image-alpha-hit/subtask_9bcdba63/scene-*.log`。该轮验证场景读取。

## Cook 复跑与批次验证

```powershell
$p = 'tmp/docs-artifacts/canvas-image-alpha-hit/subtask_9bcdba63/cook-project'
New-Item -ItemType Directory -Force -Path $p | Out-Null
Copy-Item -LiteralPath 'assets/canvas-image-alpha-hit/meproject.ron','assets/canvas-image-alpha-hit/assets' -Destination $p -Recurse -Force
crew-build -- me-cli cook $p
```

将 `me-cli` 解析到同一集成候选。该命令只在临时副本写入 `Library/Cache`。本轮受管 Cook 尚未返回运行结果，正式图集页、AH-01～07 生产命中和作者事务由 `task_3291335a` 使用同一候选双端验证。
