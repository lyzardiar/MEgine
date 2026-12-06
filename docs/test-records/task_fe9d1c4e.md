# task_fe9d1c4e Animator 二维方向混合树侧栏全名补验

按 `docs/designs/animator-blend-tree-2d-directional.md` §3、§5 验收。启动时本地及远端 `rewrite/v2` 均为 `a7cb7cd365eb34a45a2619d2a869553697289ac2`，tree `585bde88dc2454c6f4d0574d7cba5a6f98802ac6`，包含修复 `85fd828050e9037187bbbb1a3691fb59a8ff9d34`。`28016e3` 和 `ef80ade` 缺少修复及当前锁文件。主干在构建时推进至 `49aece1d89662776dae480fe68a793632498c50a`，本单证据固定在启动时选定的源码。

本单只修改此记录。读取了规格、修复记录 `docs/test-records/task_a49dc8ce.md` 及离屏入口 `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar.rs`。使用共享 `target/` 增量冻结 Windows x86_64 MSVC Release Editor，默认特性、locked、offline。共享根目录为 `G:/work/github/MEgine`，候选目录（下称 C）为 `tmp/shared-release-candidates/a7cb7cd/`，证据目录（下称 E）为 `tmp/docs-artifacts/task_fe9d1c4e/`。

| 路径 | SHA-256 |
| --- | --- |
| C/candidate.json | `338315ca8c89ecff0d549366f27d0fc5e61390e9a65253cfb94fc5360829cdf8` |
| C/me-editor.exe | `e4207151cafc84acde45f279b167523e2b11ca9143959f14d56018b3109bcf66` |
| Cargo.lock | `dece153737d506f95ee9ca00e944b6ef4b2a4da3e2bfc105b0cd3ae3149cffce` |
| E/sidebar-evidence.json | `43ba9ece8fe3f2cef9452ada6ddc2718449345bce0dc568a899d4a55c0b02b5a` |

在任务工作树执行以下命令，C 与 E 使用上述共享根下的绝对路径：

```powershell
crew-build -- python -B "$E/freeze-editor.py"
& "$C/me-editor.exe" --nographics --project . --verify-animator-blend-tree-2d-directional-sidebar "$E/sidebar"
python -B "$E/check-sidebar.py" "$E/sidebar" "$E/sidebar-evidence.json"
```

- 构建脚本调用 `cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short`，队列、构建、回放和校验均退出 0。日志和退出码留在 E 下的 `release-build.*`、`sidebar.*`、`check-sidebar.*`。
- 228／200 px 各 8 组通过。X Float、Y Float、Center Clip、方向 Clip 在 Tab 聚焦和独立鼠标悬停时均显示完整字符串，提示位于视口内、无省略且命中穿透。Center 提示跨行，第四行 Clip 两档均滚入 182 px。对应 PNG／JSON 文件名为 `long-x`、`long-y`、`long-center`、`short-long-name` 及各自的 `-hover`。证据清单逐份登记指纹，原图留在 E 的 `sidebar/{228,200}/`。
- 两档排序后焦点随方向行，Tab 留在该行，Shift+Tab 逆序返回；删除后聚焦邻行，Undo 恢复删除项。重复射线拒绝、Esc、撤销重做、保存重开、Center 清除恢复、轴互换、树模式切换、Play／Pause／Stop 均通过。两档的 `weights.json` 与前置候选 Editor 正式轨迹逐字节一致，SHA-256 均为 `bc58ad05ee7c3e3f62f8abb227f67aa6d5dfac99e7c02016f4d91db0a257b827`。
- 双端正式首跑及独立复跑、Cook／隔离 VFS／六项拒绝、BT1 与旧控制组引用 `task_54e7af1f` 签收提交 `1db19a84e22d0a3080140a69fbf216f91115ef14` 和同号原始证据。该功能矩阵对应 `6bf8a3e`，本单执行了侧栏定向补验。无本单失败或待执行项。

交接 `task_888034f9` 使用 C 中含修复的 Editor 及 E 的两档侧栏原件。
