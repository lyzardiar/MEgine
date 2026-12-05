# task_b42ec80f 渲染纹理资产、兼容归档与构建闭包

## 变更与验证范围

- `crates/me-asset/src/render_texture*`、`crates/me-asset/src/meta.rs`、`scripts/check-frost-asset-meta.py`：描述符与侧车、磁盘与 VFS 元数据发现、P0～P5 解析、暂存区配对门禁。索引只读取元数据，零 GPU 预占。
- `crates/me-scene/src/format/`、`canvas.rs`、`canvas_transaction.rs`、`prefab_diff/fields.rs`、`render_texture_binding.rs`、`vfs_io.rs`：冻结 `MSCENE57`，当前写入 `MSCENE58`。相机与 `UiImage` 绑定随场景、Prefab 和事务保存，RT 与 Sprite 的覆盖独立。
- `crates/me-render/src/render_texture.rs`：共享相机输出组件和五态帧查询接口，供运行与作者入口接入。
- `crates/me-cli/src/render_texture_pkg.rs`、`cook.rs`、`build_cmd.rs`、`web_build.rs`、`android_payload.rs`：Cook 校验元数据，三目标对启用场景计算可达闭包，按原始字节写入描述符和侧车。WebGPU 与 Android 沿用现有 BLAKE3 资产清单，坏引用映射为构建退出码 `3`。

## 本次检查

| 命令或操作 | 实际结果 |
| --- | --- |
| `python scripts/check-arch.py` | 退出 `0`，检查 26 个 crate，45 条文件长度软警告。 |
| `npm run check:asset-meta` | 退出 `0`，扫描 101 个资产，缺失与错误均为 0。 |
| 临时 Git 索引调用 `python scripts/check-frost-asset-meta.py` | 5/5，合法配对通过，缺侧车、孤立侧车、错误导入器、错误 schema 均按预期拒绝。 |
| `crew-build -- <缓存中的 v57 me-cli.exe 副本> build <旧档工程> --target windows --out <夹具输出目录>` | 退出 `0`。旧写入器从固定 RON 生成 4,980 字节的 `MSCENE57`，SHA-256 为 `0fb6a5c7aae05d9922e9aac3533e9299e50f7ac360a23342ac5d0785d49e5e9f`。输入与输出位于 `tmp/docs-artifacts/task_b42ec80f/old-writer/`，固定测试档位于 `crates/me-scene/src/format/fixtures/`。 |
| 与 `git show 4ea09e7:crates/me-scene/src/format.rs` 及同提交的 `canvas.rs` 比较归档布局 | 退出 `0`。场景、实体、图像分别有 6、78、11 个字段，顺序与类型一致，实体跳过 `snapshot_record_id` 的归档属性一致。 |
| `cargo check -q -p me-asset --message-format=short` | 退出 `0`，共享 Debug 缓存，报告工作区未使用依赖 `me-nav` 警告。 |
| `cargo test -q -p me-asset --lib render_texture` | 退出 `0`，2 通过，0 失败。覆盖 P0～P5、VFS 路径与身份优先级、全局名称冲突、描述符大小与侧车。 |
| `cargo test -q -p me-scene --lib render_texture` | 退出 `0`，3 通过，0 失败。固定 v57 RON 与 BIN 经公开入口载入后同值，旧相机与 Sprite 属性保留，重存省略未绑定字段。覆盖新档恢复、Prefab 三种字段、事务回滚与撤销／重做，以及路径首次补 GUID 和移名提示刷新。 |
| `cargo test -q -p me-cli --bin me-cli render_texture` | 退出 `0`，1 通过，0 失败。Windows 包、WebGPU 测试绑定包和 Android payload 均原样保留引用的描述符与侧车、剔除未引用资产，WebGPU 与 Android 哈希匹配。损坏引用进入 Windows CLI 出口使用的 `ScenePreflight`，WebGPU 与 Android 预检实测返回 `3`。 |
| `git diff --cached --check` | 退出 `0`。暂存区 `docs/` 仅包含本任务记录。 |

## 待批次验证

- 对集成候选执行实际 WebGPU 构建和 Android APK 打包，核对包内清单与文件哈希。桌面 Player 与 Editor 的离屏生产、Canvas 消费、Frame Debugger、像素和显存验收随本轮运行单进入批次。
- 本地临时证据目录 `tmp/docs-artifacts/task_b42ec80f/`。测试过程生成的临时工程和包由 `StagingDir` 回收。
