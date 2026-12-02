# task_89fddb9f · 2D 相机堆叠 CS-08 旧档出处与单相机复验

## 冻结版本及写入出处

- 按 [相机堆叠规格 §5 CS-08](../designs/camera-stack-2d.md) 验收。当前集成树是 `bb4a16d`，实测按任务固定使用 `016b3e1dfa3fe82dfd630b1296b51d53f36c6be8` Windows x64 MSVC Release Editor／Player。冻结清单 SHA-256 为 `1425b3dfe350bd98b656394f6eae9452817ca330365aa22ebe6dadba4c7ba2d3`。候选源码写入前后状态为空，工具链、目标配置、构建日志和两个产物指纹复核退出 0。
- 复用 `subtask_14797cfb/baseline-4162981` 的两个 Release 可执行文件。对照 `4162981f88109bbc7c653f0182f957dd40adef73` 的 Git archive 提交头、Cargo 锁、`me-scene/src/format.rs`、`format/binary.rs` 和构建日志。旧 Editor 的 `--cs08-baseline` 是已登记的离屏加载／Play／采集入口，固定采集 320×180。
- 用 `git archive --format=tar -o <writer-source.tar> 4162981 Cargo.toml Cargo.lock crates` 与 `git archive --format=tar -o <writer-plugins.tar> 4162981 plugins` 创建隔离源码。一次性例程断言 schema 33，以原版 `load_scene_ron` 读入语义种子，分别调用原版 `save_scene_ron`、`save_scene_bin`。首轮缺 workspace 的 plugins 目录退出 101，补齐同提交插件源码后退出 0。共用夹具没有写入版本库。

| 文件或角色 | SHA-256 |
| --- | --- |
| 新生成 Legacy33.mscene.ron | `83a9bc73f93311e30b3edaf9226ee496b8fa8d3c54d6e7bbd519a78ecc90f779` |
| 新生成 Legacy33.mscene.bin，头为 MSCENE33 | `975ab845871c7a24333c03168b8de0af9cd95fe1fedd5e6fee9e81a1da31990e` |
| 4162981 Editor／Player | `9ffad213b29d47b1ee1196d659643d6df24de212bef5a6a0f0b2b2af6f95865d` ／ `1ddc33b441a5cfeec88bcea4723bc5194b7a6e9195a123ebe1a60d05b1a3481e` |
| 016b3e1 Editor／Player | `3db2802cc1b56398c6ef193102c2f102dd3ab08dd421593c19206944e21f8bbe` ／ `6c7f7bccdab69415eea82f4be694ef958d02364a06de5ad60d6cb3baf52fc07d` |

## 实测结果

- **CS-08 通过。** 旧版两端与当前两端从同一隔离项目读取同一份 RON／BIN。14 次宿主运行均退出 0，中心为不透明蓝、角点为不透明黑。6 组逐宿主跨代对照、7 组同宿主 RON／BIN 对照和 4 组 Pixel Perfect 最近邻 2 倍对照均为 **0 LSB**，适配器同为 AMD Radeon RX 6800 XT／Vulkan。
- 新候选两端、两种格式、两档的点击快照均为 `0 → 0 → 1`，只发布一个全局 Canvas 根，没有堆叠成员。旧 Player 两档两种格式各记录一条点击。旧 Editor 入口仅用于 320×180 的基准帧、像素和适配器对照。
- 12 份帧调试报告分别包含一次 `clear_pixel_perfect_ref`、`world_sprites_2d`、`pixel_perfect_upscale`、`canvas_overlay_2d`，无 `camera_stack_2d` 阶段。首轮取证误读 `stage_tag`，脚本退出 1。复核原始报告的 `pass_label` 和 SHA-256 后脚本退出 0，保留首轮回执。

## 命令及证据

主工作区产物在 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-016b3e1/cs08/`，隔离项目及旧写入器源码在 `tmp/docs-artifacts/cs08-89fddb9f/`。所有运行均离屏。

- 从旧源码隔离目录执行 `cargo run --locked --offline --release -q -p me-scene --example cs08_writer -- <seed.ron> <Legacy33.mscene.ron> <Legacy33.mscene.bin>`。实际参数及目录见 `writer-start.json`，退出码和日志见 `writer*.log`、`writer*-exit.txt`。
- `verify-cs08.py` 使用旧 Editor `--cs08-baseline`、当前 Editor `--canvas-stack-probe`、两代 Player `--headless-capture --canvas-event-script`。精确 argv、退出码、适配器、帧与报告指纹见 `acceptance.json`。从任务工作树执行 `python -B <cs08>/verify-cs08.py --reuse` 复核原始产物，退出 0。验收回执 SHA-256 为 `e652fc605a0e696db861edf713df2bb40abfdd848b9c7d1a132558fc10bd7270`。
