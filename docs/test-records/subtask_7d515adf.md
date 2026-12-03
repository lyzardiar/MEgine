# subtask_7d515adf · 3D CPU 粒子原生 Player 绘制与定步报告

按 `docs/designs/particles-3d-cpu-billboard.md` §2、§5 及 `docs/test-records/task_c882ac4c.md` 接线。代码修改限 `me-player`，共享绘制依赖 `subtask_5827b1f5`。

## 变更与采样

- `crates/me-player/src/presentation.rs` 从 `ParticleRuntime3D::simulation()` 准备共享 `ParticleDrawFrame3D`，提交给 `ExtractedScene`。窗口、普通离屏和帧调试使用同一帧准备入口。相机统计使用同一渲染筛选函数 `submitted_quads(&ExtractedCamera)`，沿用渲染选择的相机及 2D 相机栈的 3D 回退规则。
- `crates/me-player/src/{args,headless_capture,main,particles_3d_report}.rs` 支持 `--headless-capture [PNG] --frames N --particles-3d-report <JSON>`。输出路径要求 `.json` 普通文件且与其他输出区分。按已提交的固定步记录 `F0..FN`。输入回放和其他专用帧调度会改变固定步范围，CLI 会诊断组合冲突。
- `crates/me-player/tests/particles_3d_report.rs` 建立运行时归档夹具，覆盖单独 F0、F0–F7 主发射器计数、出生序号 `0/1/4`、零 Alpha、零边长、视锥外活粒子及相同固定步的输出像素。

## 独立审计字段映射

原始报告 `schema_version=1`，包含 `host`、`scene`、`fixed_dt`、`adapter`、`backend`、`driver`、`driver_info`、`format`、`width`、`height` 与 `frames`。`scene=null` 代表内置演示场景。每帧按持久 `entity_id` 排序发射器，`seed` 为实际会话种子，未启动时为 `null`。粒子沿出生序排列，`size` 为世界空间完整边长，`color` 为线性直通 RGBA。

| 独立审计输入 | Player 原始来源 |
| --- | --- |
| `p3d01.fixed_dt`、`p3d01.seed` | 顶层 `fixed_dt`、主发射器 `seed`。同批 `FixedStep` 夹具的主发射器 ID 为 `1010`。 |
| `p3d01.player.frames[]` | `frames[].frame` 和同一帧主发射器的 `requested/spawned/expired/invalid/dropped_capacity/alive`。`frames[].frame` 是整个会话的固定步，`emitters[].fixed_step` 是各发射器会话进度。 |
| `p3d01.player.birth_sequences` | 逐帧读取主发射器 `particles[].ordinal`，按首次出现顺序去重。 |
| `p3d01.player.loop_first_birth_frame` | 发射器 `1020` 首次有 `spawned > 0` 的 `frames[].frame`。 |
| P3D-02／05 逐步对账 | `emitters[].particles[]` 的 `ordinal/center/color/size/age_ticks/life_ticks`、发射器 `diagnostic` 与 `cameras[].submitted_quads`。显示相机通过 `cameras[].entity_id` 对齐，回退虚拟相机为 `null`。 |
| P3D-03 与 P3D-06 | P3D-03 线性像素由冻结候选探针采集。P3D-06 元数据由顶层适配器、场景、目标尺寸和 `frames[].frame` 关联；审计 `format=RGBA8` 对应解码后的像素布局，原始报告 `format` 为 WGPU 目标格式。原始 RGBA8、2D 顺序和帧调试事件来自各自的见证。 |

复现命令在仓库根目录运行：

```powershell
cargo test -q -p me-player --bin me-player --test particles_3d_report -- particles_3d_report --nocapture
cargo run -q -p me-player -- --project assets/particles-3d --scene assets/scenes/FixedStep.mscene.ron --frames 7 --headless-capture tmp/docs-artifacts/subtask_7d515adf/f7.png --particles-3d-report tmp/docs-artifacts/subtask_7d515adf/f7.json
```

## 定向验证

原始回执目录 `tmp/docs-artifacts/subtask_7d515adf/`。临时 `render-contract` Cargo 工作区组合本单 Player 源码与同批 `subtask_5827b1f5` 的 `me-gpu`／`me-render` 实现，使用受管共享 `target/`。共享渲染源码清单 `render-sources.sha256` 的 SHA-256 为 `5e3d47e7f67e08402c5882dab0d108753b5d7998b9e1417bf953ac869ffe193d`。

| 命令 | 实际结果 |
| --- | --- |
| `cargo check -q -p me-player --tests --message-format=short --manifest-path tmp/docs-artifacts/subtask_7d515adf/render-contract/Cargo.toml` | 退出 0，Player 与新增测试源码通过类型检查。日志 `check.log` SHA-256 为 `aa1180a724bf6aa10eef89c8ac64b4c755118e4b2e9015184493f1dd12c859db`。 |
| `cargo test -q -p me-player --manifest-path tmp/docs-artifacts/subtask_7d515adf/render-contract/Cargo.toml --bin me-player --test particles_3d_report -- particles_3d_report --nocapture` | 退出 0，CLI 单测与离屏集成测试各通过 1 项，共 2 通过、0 失败。日志 `test.log` SHA-256 为 `0670e5bc687318e82e087a0021cbbead8fb89c1dfac9c95b2c98892ce6d392ce`。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` | 六个改动的 Rust 文件均解析成功，退出 0，文件未被重排。 |
| `git diff --cached --check` | 退出 0。 |

离屏实测适配器为 AMD Radeon RX 6800 XT，后端 Vulkan，驱动 AMD proprietary driver 26.11.2（AMD proprietary shader compiler），目标格式 `Rgba8UnormSrgb`。F0 空池，F0–F7 计数及裁切符合断言，零 Alpha／边长粒子保留在存活池且提交数为 0。F4 开关报告的 PNG 字节一致。夹具 BLAKE3 为 `2e15eacb6cf15ea92e7890910eaed42eb10c6b375e78a0bd0dba108400e0c553`，对比 PNG 的 BLAKE3 为 `8be0c8381fdee7e28a33c34724776fe9dac26c26d9036d5052b6d417149319da`。

待批次验证包括共享 Release 冻结、整合分支夹具复验与原生 Editor／Player 对账，由 `task_7f6f6a1a` 执行。此次定向测试使用同批渲染源码快照，结果对应上述源码清单和适配器。
