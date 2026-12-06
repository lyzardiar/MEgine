# task_37deff26｜开放边缘编辑视觉状态

- 变更路径为 `docs/designs/edge-collider-2d-ue.md`、`docs/images/edge-collider-2d-ue.svg` 及本记录。UE 按开放边缘规格 §3 与 EC-07，沿用 Polygon 的入口、选点和捕获约定。设计宽栏为 320 px，窄栏为 200 px。两种宽度各含开放链编辑、非法释放回滚、退化映射和 Play 只读四组设计构图。
- 在任务工作树运行 `python tmp/docs-artifacts/edge-collider-2d-ue/verify-layout.py`，退出码 0。检查 SVG XML、本地链接、8 组构图的按钮尺寸、顶点底形和顺序、逐段邻接、插入中点以及悬停和选中标记。四点 `U` 各三条边，回滚后的三点 `H'` 各两条边，两组均无末首接线。只读和退化构图的插入手柄均为零。
- 运行 `python tmp/docs-artifacts/edge-collider-2d-ue/render-layout.py`，退出码 0。通过 Edge `--headless=new` 的 `--dump-dom` 与 `--screenshot`，100 个 SVG 文本边界检查通过，目视抽检 200 px 栏的按钮、点数、首错、只读和端点辨识。PNG 为 1024 × 750，SHA-256 为 `6cc12c04b23a0a7d13e5f5e67be02b84aadbaf23814aedadd727229470237dcf`。原始输出、DOM 和本地校验脚本在 `tmp/docs-artifacts/edge-collider-2d-ue/`，可维护的 SVG 设计配图由 UE 文档引用。
- 提交前执行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`。本任务完成规格与离屏设计构图验证。原生 Release Editor 的 EC-07 事务回放、200／320 px 实际布局、退化阻断和 Play 输入捕获取证待共享验证单提供候选提交、二进制 SHA-256、夹具与帧路径。编辑器字体度量、交互命中和事务状态需使用该候选复核。
