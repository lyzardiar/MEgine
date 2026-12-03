# task_d6652bb3 · 2D 拖尾渲染规格校验

- 变更路径为 `docs/designs/trail-renderer-2d.md` 和本记录。调研基线 `a5c6ed5`，核对 `docs/designs/sprite-sorting-group.md` §2–4、`docs/designs/frame-debugger.md` §3–4，以及 `crates/me-app/src/lib.rs`、`crates/me-render/src/sprite_pass.rs` 和 `crates/me-render/src/frame_2d.rs` 的入口。
- `python -` 内联校核退出 `0`。按规格输入逐步复算 TR-01、TR-03～05 的存活队列及两个阈值相等案例，用正交坐标和多边形覆盖复算 TR-02 四个探针，用 sRGB 转换复算直线三档灰值 `207/152/233`，并按 TR-06 绘制层序复算 `MYGM/MYYM`。同时确认两个相对规格链接存在、五行真值表列数一致。校核输出 `PASS TR-01 through TR-06 design arithmetic and coverage, Markdown links and columns`，无本地文件产物。
- 待批次执行实际 TR-01～08，包含 GPU 色靶、冻结逐 Draw 取证、历史二进制兼容与 Editor 操作。当前基线只有 `World2dOrder` 与世界流，分组排序落地或复用由共享运行时负责。关注固定步世界变换是否及时、三角带与现有来源是否按组混排，以及冻结几何是否隔离实时 GPU 缓冲。候选及原始证据按规格 §4–5 留在 `tmp/shared-release-candidates/<shortSha>/` 和 `tmp/docs-artifacts/trail-renderer-2d/`。
