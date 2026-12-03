# subtask_447e4945 共享固定步换装、蒙皮与 Player 预检

## 变更范围

- `crates/me-scene/src/sprite_parts_2d.rs`、`sprite_parts_2d/` 提供组根稳定 ID、类别与部件 ID 的换装入队接口，解析作者绑定及候选部件，按固定步采样顺序提交选择并共享组骨骼矩阵。
- `crates/me-scene/src/animation_2d/` 接动画固定步和共享轨道过滤，保留成员颜色轨道。脚本固定步回调之前截取队列，回调中入队的请求在下一步取出。
- `crates/me-scene/src/format/legacy.rs` 补齐历史蒙皮结构的序列化派生，保留原归档字段布局。
- `crates/me-render/src/sprite_pass.rs`、`sprite_skin.rs` 原子提取部件网格和源 Sprite，复用 LBS 并计算切片 UV。
- `crates/me-editor/src/scene_ops.rs`、`scene_skin2d_overlay.rs`、`timeline_2d_actions*` 接场景同步、播放和时间线预览，诊断无效成员并绘制其作者 Sprite。
- `crates/me-player/src/main.rs`、`presentation.rs`、`presentation/tests.rs` 接正式场景启动预检与部件源预载。

依据 `docs/designs/sprite-skinning-2d-part-swap.md` §1–2、§4 和 SW-01/02，依赖 schema 提交 `7771241`。

## 本次验证

验证命令使用受管 Cargo 与主工作区共享 `target/`。

- 候选 `6cb7eb3` 的 `cargo check -p me-player --tests --message-format=short` 通过，退出码 `0`，覆盖正式启动预检单测的类型检查。随后同步 schema 兼容修正。
- 提交门禁 `check-arch` 与资产 sidecar 检查通过，分别报告 36 条文件行数软限制提示及 77 项资产零配对错误。
- `cargo check -q -p me-editor --message-format=short`，复检通过，退出码 `0`。保留原有多边形顶点未读字段提示。
- `cargo test -q -p me-scene --lib sprite_parts_2d::tests --message-format=short`，4 通过，0 失败，退出码 `0`。覆盖 F14/F15、固定步回调延迟、共享矩阵、网格和 UV、无效成员静态回退及轨道过滤。
- 前两轮定向测试因共享缓存返回旧 `me-asset` 而未能编译。触发当前源码的增量失效后，场景和 Player 定向用例均进入执行阶段。
- `cargo test -q -p me-player shared_sprite_player_startup_rejects_missing_root_before_presentation --message-format=short`，复验 1 通过，0 失败，退出码 `0`。缺失组根在渲染初始化前返回 `GroupMissing`，成员稳定 ID 为 `12`。首轮夹具使用运行快照，已调为正式场景文档。
- `git merge-tree --write-tree HEAD 23b7db7`，退出码 `0`，验收驱动分支合并预检无冲突。

## 待批次验证

- SW-01/02 正式候选的 Editor Game 和 Player 双端固定步重放、像素对照及非法场景进程退出码与抓帧产物检查，由验收驱动执行。
- 需要核对真实部件资产和源切片的加载与 GPU 预载覆盖，以及 Tint、Flip、排序在双端的组合表现。
- 本单快速检查未生成截图或构建导出包。批次原始回执使用 `tmp/docs-artifacts/` 下的独立目录。

## 父分支冲突复验

- 合并父分支 `agentcrew/task_62a650eb` 的 `220c615`。唯一冲突位于 `crates/me-scene/src/format/legacy.rs`，保留父分支对 `SpriteSkinV49` 的测试构建 `serde(default)` 和 `Default` 实现。归档字段布局保持原样，处理后的文件与父分支 Git blob `8a26b5d` 一致。
- `git diff --cached --check` 通过，`git ls-files -u` 无输出。父分支引入的配对资产经 `npm run check:asset-meta` 检查，79 项资产、0 错误，退出码 `0`。
- 在当前合并工作树执行 `cargo test -q -p me-scene --lib sprite_skin_2d --message-format=short`，9 通过、0 失败、309 筛除，退出码 `0`。覆盖旧 RON、冻结 `MSCENE49` 以及新格式往返。
