# task_33fb8d69 · 2D 虚拟相机混合与 Inspector

## 变更范围

- me-render 与 me-scene 接入两候选稳定 ID 选举、固定步混合、中途打断、实时 Base 后备和 Screen／Overlay／RT 排除。
- me-scene 接入 RON 和 MSCENE53，保留 MSCENE52 解码路径。场景、Prefab、复制及作者事务使用稳定引用。
- me-editor 接入虚拟相机和 Rig Inspector、独立预览、输入与撤销，并提供 Editor 原生无头回放。me-player 接入 Player 原生无头回放。me-ui-bridge 共享 JSON 场景动作、Canvas 命中与逐帧回执。

## 本次检查

| 范围 | 命令 | 结果 |
| --- | --- | --- |
| 夹具生成及独立真值预检 | `python -B tmp/docs-artifacts/task_33fb8d69/verify-virtual-camera-2d.py --preflight --output tmp/docs-artifacts/task_33fb8d69` | 退出 0，21 个用例、134 帧 |
| 改动 Rust 文件语法解析 | `rustfmt --edition 2024 --config skip_children=true --emit stdout <改动的 Rust 文件>` | 退出 0，只读取，不改写文件 |
| 暂存差异完整性 | `git diff --cached --check` | 退出 0 |
| 提交门禁 | `python scripts/check-arch.py` 及钩子资产元数据检查 | 提交退出 0，25 个 crate，40 条软限警告，资产元数据错误 0 |
| Editor 与 Player 定向编译 | `cargo check -p me-editor -p me-player --message-format=short` | 复检退出 0，Editor 与 Player 均通过类型检查。之后为通过文件行数硬限，将撤销反向执行移至 `transaction/reverse.rs`，语法解析和提交门禁通过 |
| 场景选举、打断及 3D 粒子归档回归 | `cargo test -q -p me-scene --lib --message-format=short -- virtual_camera particle_3d_tests` | 对候选 `b88d7478ff30800c44289c40db6f2d96444e5372` 复跑退出 0，6 通过、0 失败、323 未选中。首轮退出 1，因共享 target 的 serde_core 依赖输出路径不存在，未执行用例 |

预检回执在 `tmp/docs-artifacts/task_33fb8d69/run-0cfdc3a7aa53/receipt.json`。SHA-256 为 `182c74c623adc0465a2135b83dbedd4dd4efb996e914450d8b0df2270ec8d250`。夹具脚本来自 `origin/agentcrew/task_ed7bd9d8`，SHA-256 为 `36a5c9a3a62fad69300dc91d4cc439b076cfdce5bdef345f58ed135251cfefb8`。

MSCENE52 冻结解码记录的 74 个字段已与基线写入类型和顺序逐项对照。MSCENE53 写入断言已经更新。

双端回放共享同一 JSON 契约与 Canvas 输入证据格式。此处的夹具预检仅验证生成和独立真值，原生宿主的逐帧结果由集成候选回执确认。

## 待批次验证

- 使用冻结候选执行 VC-01～VC-05。Editor 使用 `--nographics --verify-virtual-camera-2d <scenario.json> <output-dir>`，Player 使用 `--verify-virtual-camera-2d <scenario.json> <output-dir>`。
- 核对投影与离屏像素、Canvas 叠层和捕获取消、Editor 预览焦点和事务计数、归档往返及 Prefab／复制重映射。保留逐帧 JSON、Game PNG 和 Inspector PNG 在 `tmp/docs-artifacts/`。

## 合入预检返工

- 合入 `rewrite/v2` 的 `35a0493`，解决原预检报告中的 47 个冲突。随后合入 `e769d1a` 的 Prefab Editor 更新，自动合并通过。Player 保留基线回放入口，并注册虚拟相机入口。
- 最终场景写入使用 `MSCENE55`。`format/legacy/v53.rs` 保留已发布的共享骨架格式，新增 `format/legacy/v54.rs` 冻结 Canvas SpriteSwap 格式。逐项对照了 `MSCENE54` 的 75 个实体字段和归档顺序，并增加迁移到 `MSCENE55` 的回归用例。上文的 `MSCENE53` 为初版候选的写入版本。
- `cargo check -p me-player --message-format=short` 退出 0，3 条未使用项警告。后续 Prefab 合并只变更 Editor 和文档，Player 检查结果继续适用。
- `cargo check -p me-editor --message-format=short` 在 `45f13fa` 退出 0，2 条未使用项警告。
- `cargo test -q -p me-scene --lib --message-format=short -- virtual_camera particle_3d_tests canvas_sprite_swap_reads_published_v53` 在 `45f13fa` 复跑退出 0，8 通过、0 失败、337 未选中，覆盖虚拟相机、3D 粒子以及 `MSCENE53` 和 `MSCENE54` 迁移。首轮退出 1，共享 `target` 中 `cfg-if` 的依赖输出路径不存在，用例未执行。
- `python -B scripts/verify-virtual-camera-2d.py --preflight --output tmp/docs-artifacts/task_33fb8d69/merge` 退出 0，21 个用例、134 帧。回执为 `tmp/docs-artifacts/task_33fb8d69/merge/run-5c6703fef77c/receipt.json`，SHA-256 为 `1d4a049094ac43d11571408e21f049610d16dfb8e73b7188a11315f1953f9507`。
