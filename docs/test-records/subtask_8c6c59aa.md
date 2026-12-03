# subtask_8c6c59aa｜复合碰撞体 2D 作者验证

`crates/me-editor/src/headless_composite_collider_2d.rs` 和对应子目录注册后台验证。回放复用 `headless_polygon_collider_2d/replay.rs` 的 `EditorInputController`，从已布局的工作区树读取命中和裁剪，从生产 Scene 预览读取同次发布的组与成员状态。默认逻辑尺寸为 `880×640`，验收断言 Inspector 宽度实测 `200 px`。各序列独立记录，断言失败后主命令返回非零并打印带新目录的复跑入口。

- `CO-UE-03` 通过真实菜单、指针、滚轮和快捷键验证添加组件、批量确认／取消、非法来源拒绝、双向定位、同值换组、换组、清除、删除、Undo／Redo 和同名复建。Play 检查归组入口点击与 Tab 焦点，来源位置由夹具模拟运行时改动，按 Editor 的单步快捷键发布新代，Stop 复核作者姿态、几何及撤销深度。新 RON 与当前二进制重开同一份有效／缺失绑定混合场景。
- `CO-07.legacy` 使用 `crates/me-scene/tests/fixtures/composite-collider-co07-v41.mscene.{ron,bin}`，对照静态 Box、Circle、Capsule、Polygon、独立物理槽和 Tilemap 的第 0 帧查询、逐步触发事件及分块更新。
- `CO-07.tilemap-slot` 通过 Inspector 将 Tilemap 同实体的独立 `Collider2D` 归组，核验旧独立句柄消失，两块 Tilemap 句柄、查询与触发事件身份保持。

## 快速检查

- `rustfmt --edition 2024 --emit stdout --quiet --config skip_children=true <变更的 Rust 文件>` 退出码 `0`，检查语法解析。
- `cargo test -q -p me-scene --lib generate_co07_frozen_witness` 退出码 `0`，生成时临时测试 1 通过、0 失败。逐字段比对 `426d4b9` 写入布局与现有冻结 v41 类型，生成 `MSCENE41` 后用现有读取入口与旧 RON 对账。生成器已清理，冻结二进制为 29,808 字节，SHA-256 `6ac602ac00af2a75d63ad2f7b7d8c4d7f01a88ae8455871342123cbb1a19fd7c`。
- 首轮 `cargo run -q -p me-editor -- --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/co07-debug-01` 退出码 `101`。联调使用的早期归档源码在 `prefab_instance/references.rs` 和 `prefab_transaction.rs` 分别报 `E0499`、`E0500`，未进入 CLI。源码清单在 `tmp/docs-artifacts/composite-collider-2d/co07-debug-01-overlay.json`，下轮使用归档提交 `0b462a3` 自动合流后的代码。
- 第二轮在合流树 `11befceff3171ba9c61d43747748d1ac932956bd` 上运行，退出码 `1`。`CO-07.legacy` 和 `CO-07.tilemap-slot` 通过。`CO-UE-03` 已验证 `200 px` 布局、5 次滚动和 Play 只读中心命中，Tab 时焦点仍在 Hierarchy。探针已用正式 `Ctrl+3` 路由聚焦 Inspector，并在键盘事件回执中记录焦点面板。
- 第二轮报告 `tmp/docs-artifacts/composite-collider-2d/subtask_8c6c59aa/co07-debug-02-editor-author-receipt.json` 已保存在主工作区，SHA-256 `4bc29f59af851c05a8a96e34dcbf819ead9240e9cfd0eefa66264b0364c52f0f`。
- 第三轮退出码 `101`，共享增量缓存提供的 `me-physics` 缺少当前源码已有的三项预览接口，编译报 `E0599`。后续通过 `crew-build -- python .tmp/co07-source-check/replay.py` 在同一受管任务内刷新本地 `world2d.rs`、`world2d/composite.rs`、`world2d/step.rs` 时间戳并调用下方 Cargo 命令。第四轮 3 通过、0 失败。随后分开记录物理固定步和 Editor 的 Play 计数。
- 最终第五轮合流基线 `3e62776`，退出码 `0`，3 通过、0 失败。`CO-UE-03` 记录 141 条操作及检查点、7 次滚动，Play 第 0／1 固定步组代次 `1→3`，Stop 恢复历史深度 `4/1`。Stop、新 RON 重开和新二进制重开均记录第 0 帧。旧 RON 和 `MSCENE41` 各通过 7 条射线、14 个触发事件及两块 Tilemap 的更新对照。
- 最终报告与新 RON／`MSCENE43` 归档保存在主工作区 `tmp/docs-artifacts/composite-collider-2d/subtask_8c6c59aa/co07-debug-05/`。`editor-author-receipt.json` SHA-256 `fe45d640490d424f2d405387e95abf95ce7a04ac238f1f227ec1132e1720f65f`，Editor SHA-256 `4667fd3f329cdffa126931746404b1893ae9a07558bd7919e97eab3699cb065f`。临时联调源码与脚本清理完毕。

## 复跑与批次

```powershell
cargo run -q -p me-editor -- --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/co07-rerun
```

候选 Editor 可直接执行相同参数。视觉验收附加 `--composite-collider-capture` 后保存检查点的离屏帧。`editor-author-receipt.json` 保存实际裁剪、命中、焦点、Undo 深度、稳定 ID、快照代次、夹具与可执行文件 SHA-256、用例结论及复跑参数。复跑使用新的输出子目录。项目正式同提交 Release 双端执行及视觉走查转入既有 QA 任务。
