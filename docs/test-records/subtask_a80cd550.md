# subtask_a80cd550 · 3D CPU 粒子场景归档

- 规格为 `docs/designs/particles-3d-cpu-billboard.md` §1 和 §5 P3D-05 的归档兼容部分。
- `crates/me-scene/src/format.rs` 导出 `SerializedParticleSystem3D`，以可缺省的作者字段采集 3D 粒子。共用记录还原仅插入作者组件，覆盖场景快照和删除撤销。`format/upgrade.rs` 与 `format/spawn.rs` 复用 VFX 字段校验，保存拒绝非法值并报告实体 ID、名称和字段，场景快照打开时保留原值供修复。
- `crates/me-scene/src/format/binary.rs` 写出 MSCENE52；`format/legacy/v51.rs` 按基线布局读取 MSCENE51，早期适配器也将 3D 字段置为 `None`。本分片范围止于归档及快照的数据层。

## 本地检查

| 命令 | 范围与实际结果 |
| --- | --- |
| `cargo run -q -p me-scene --example generate_particles_3d_legacy_v51` | 在 `556c58d6573622a4b70e0ba55abc4322fd5d881f` 的未改动写入器上生成成对固定夹具，退出 0。RON 入库前按仓库文本换行规范转为 LF。 |
| 基线字段静态对账 | MSCENE51 的 73 个实体字段、5 个场景字段及归档跳过标记与基线布局匹配。 |
| `git diff --cached --check` | 退出 0。 |
| `cargo test -q -p me-scene --lib -- particle_3d_tests isometric_schema particle_subemitter_tests` | 最终复测 14 通过、0 失败、312 项未选中，退出 0。覆盖 5 个新归档用例及 9 个等距网格／2D 子发射器回归用例。使用受管 Debug 队列、共享 `target/` 和上游 `me-vfx` 修复提交 `f61765ec281ac3aec901f6b69e4f082caf5b72c4`。 |

定向用例见 `crates/me-scene/src/format/particle_3d_tests.rs`，断言旧格式的 3D 字段缺省为 `None`，逐项比较 2D 作者组件、相机跟随、子发射器引用与父子顺序。新格式覆盖所有 3D 作者设置、Sprite GUID／路径／切片、非法曲线字段、删除撤销和实际粒子会话前后的归档一致性。

首轮 13 通过、1 失败，退出 101。Play 快照断言误用文档 ID，已在 `706bb56abe9f574f951fd576ff3ef5e69f7cf74e` 改为快照 ECS 句柄键。第二轮使用上游早期提交 `20c518dddd5ff79941de89c1ffddaca6df8d4f04` 时，`me-vfx` 在 `simulation.rs:513` 访问私有的 `EmissionSchedule::duration`，报 E0616 并退出 101。最终复测使用上游已推送的字段可见性修复，测试完成后已清除临时验证覆盖层。

## 固定夹具

文件均在 `crates/me-scene/src/format/fixtures/`。旧样本包含 ID 40 的 2D 发射器、ID 82 的跟随相机、ID 75 的子发射器及明确的缺失目标 ID 999。

| 文件 | SHA-256 |
| --- | --- |
| `particles_3d_legacy_v51.bin` | `89a4a0d6818f5c87164d79250946e5203577041942d120b3965227730b165bce` |
| `particles_3d_legacy_v51.ron` | `573435fd40d74a9ed139934262b9ca4ea811b4201840392010421c219af6d2d0` |

本地生成器及定向输出位于 `tmp/docs-artifacts/subtask_a80cd550/`。`generate_particles_3d_legacy_v51.rs` 放到基线的 `crates/me-scene/examples/` 后可执行表中命令。

| 本地测试日志 | SHA-256 |
| --- | --- |
| `me-scene-directed-first.log` | `90223ecb8382aee7dc82d46adf09023f53f3a7fb2960fde3e35609c3a4db2a2d` |
| `me-scene-directed-upstream-compile.log` | `6461943d98bdca5c0c8072999329ae1fe330cc6be0d76ab7389d6952de0b9605` |
| `me-scene-directed.log` | `d41f0ee1d8cfc869ee3d10c048f6a6e242098c44af83463f67e514b6df9d8e8b` |

## 待批次验证

主程序合流后验证跨分支接口和生产 Cook 的 Sprite 依赖，再在 Editor 作者流程验证正式保存、Play／Stop 和撤销。P3D-05 的预算压力及双端离屏验收归对应分片与 QA。
