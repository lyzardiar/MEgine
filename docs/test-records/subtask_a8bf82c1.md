# subtask_a8bf82c1 · SpriteShape2D 渲染

## 变更范围

- `crates/me-render/src/sprite_shape_2d.rs`、`sprite_shape_mesh.rs`、`sprite_shape_pass.rs` 和 `sprite_shape_pass/` 提供组件、局部裁剪、铺边、视锥投影、图集绑定、诊断与定向用例。
- `crates/me-render/src/{lib.rs,extract.rs,extract/preview.rs,frame_2d.rs,frame_2d/pass_helpers.rs,sprite_pass.rs,sorting_group.rs,tilemap/pass.rs,camera_stack_2d/render.rs}` 接入共享场景提取、画家序、2D 光照和像素相机。
- `crates/me-editor/src/{canvas_preview.rs,viewport_scene.rs}` 和 `crates/me-player/src/presentation.rs` 同步双端资源绑定并应用 Scene 隐藏状态。

## 本次检查

| 命令 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 0。 |
| `python scripts/check-arch.py` | 退出 0，25 个 crate，42 条存量文件行数警告。其中本次接线触及的 `canvas_preview.rs` 仍高于 600 行软上限。报告为 `tmp/docs-artifacts/subtask_a8bf82c1/check-arch.log`。 |
| `cargo check --locked -p me-render --message-format=short` | 首轮退出 1，模块文档注释位置和三角形数组闭包类型已修正。 |
| `cargo test --locked -q -p me-render --lib sprite_shape_pass` | 首轮退出 101，帧统计字段调用修正后复跑退出 0，4 项通过、0 项失败、88 项过滤。日志为 `tmp/docs-artifacts/subtask_a8bf82c1/me-render-tests.log`，SHA-256 为 `37bbb7ca43b408f1e8b1956184fe5293d4b61cae6e6fc95fe3b5e65868eb46bf`。 |

覆盖凹形填充裁剪、铺边双 UV 模式、锐角平切、负缩放草顶朝外、画家序、断链通道隔离和非法几何同帧恢复。离屏夹具将图集 padding 从 2 重烘为 8，再删除图集页触发源图回退，两次变化的最近邻像素都与首次抓帧一致，局部网格重剖分增量均为 0。

定向验证依赖父任务已集成的几何 `87b3280` 与 GPU `9d32eac` 接口。本工作树局部验证使用逐文件核验的临时源码覆盖，测试通过后已清除。清单为 `tmp/docs-artifacts/subtask_a8bf82c1/upstream-overlay.tsv`。

## 合并冲突复测

- 使用 `git merge -X ignore-cr-at-eol agentcrew/task_13f171e4` 合入父分支 `677473d`。`crates/me-render/src/tilemap/pass.rs` 采用父分支的等价模式排列，保留 SpriteShape 排序层光照接线。`git diff --cached --check` 退出 0，`git ls-files -u` 无输出。
- 在合并后的源码上运行 `cargo test --locked -q -p me-render --lib sprite_shape_pass`，退出 0，4 项通过、0 项失败、88 项过滤。日志为 `tmp/docs-artifacts/subtask_a8bf82c1/merge-me-render-tests.log`，SHA-256 为 `21f8485f5d27113f7fccf22dee5d65c263687b9402245c5a62a6dc8d5c16f122`。

## 待批次验证

- 在集成候选上验证组件归档、Player 启动预检、Scene 控点编辑和双端离屏像素验收。实际附件和回执留在 `tmp/docs-artifacts/`。
- 定向用例对拍最近邻采样。线性采样、光照和 Pixel Perfect Camera 的双端像素结果由集成验收确认。
