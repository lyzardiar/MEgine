# task_6a27efd2 静态网格 LODGroup 夹具验收

按 [规格 §4](../designs/static-mesh-lod-group.md#4-可执行双端真值) 交付三套独立网格、共用相机脚本与实现前旧档。工作分支核对起点为 `518f8de`。

## 子 QA 结论复核与缺陷定级

| 项 | 优先级与结论 | 证据 |
| --- | --- | --- |
| 静态网格缺件 | P1，已关闭。三个等级同源、单一静态三角列表，分别为 120／48／12 三角，各有稳定 GUID。 | `assets/static-mesh-lod-group/assets/meshes/CubeLOD{0,1,2}.glb` 及对应 `.meta`，`crates/me-asset/tests/static_mesh_lod_fixtures.rs` |
| 双端相机输入和真值缺件 | P1，已关闭。用一个数据文件定义 LD-01～04，包括同帧双视口反序、阈值点及两侧、正交前向移动、镜像缩放和 Resize。 | `assets/static-mesh-lod-group/camera-script.json`，SHA-256 `59def619474fa17526ecc19cd77b68fa6aaf6196a20b5e767cdf0590821f75a4` |
| 未分组旧档 | 输入复核通过。子单 `d1a612f4b8814e29039c0eec1ef3de24f6b772c6` 已包含，工作分支文件与子单一致。 | `assets/static-mesh-lod-group-history/`，`crates/me-scene/tests/lod_legacy41.rs`，[子单回执](subtask_81e1a308.md) |
| 集成候选实际 Draw | P1 Release 门禁。核对起点缺少 LODGroup 实现和 §5 双端验收入口。各夹具共享同一集成依赖，合并为一项，由 `task_8737babd` 在集成提交复核。 | 入口复查 `rg -n 'lod_group|verify-static-mesh-lod|LODGroup' crates scripts -g '*.rs' -g '*.py'`。实测复跑命令按规格 §5。 |

## 固定输入指纹

| GLB | GLB SHA-256 | 小端 u32 索引流 SHA-256 |
| --- | --- | --- |
| CubeLOD0 | `e2745d19a6c0398927b582b0f3dda5ff6657b5cc8d9aa6c43619a98c9d4b95d0` | `6d1d59d0a1c5a4539f3079e6bfa5e97bf9194910c6d5ef336ee8b3db088fe5e5` |
| CubeLOD1 | `2f4bc2ebcb228496f357a14c3126ca89e4b5459eb0e3385c24522f151782c635` | `a1d5762fb818bc296b7e2c5eac684fc5e50e7d62e7d2db0de21a31dfad94e9e5` |
| CubeLOD2 | `fef9e15a5535ad6bb38bf6610490fb1896f3beee7d01d6eee77ba403f1c73247` | `11635a373f5ea68cd485278d65c7266a42cff45748c19f3f76bc133e81d132ec` |

旧 BIN 由实现前提交 `cf3a4ca902a9881d3e0381d671e3e6c7791ff267` 的正式归档入口生成，前八字节为 `MSCENE41`。旧 BIN SHA-256 为 `403d65c0641466009228d5ba506b6d33d89dd3f61b8254159bd760657164aa69`，旧 RON 为 `6999390271ae26b47411e4f188acad5c5e718bbce9229cc74a8032be5554a22c`，原内建 Cube 顶点与索引流为 `8e910f3d1398f5dfb1dd36260795cf0e6695cd2a031cb4e2919b2d566474432b`。历史 Player 的 RON／BIN 抓帧文件 SHA-256 均为 `adb7c326a569ecfa15da9601cceaf013d2f3783c3a5e859e1eae7e2023344646`，日志均记录 2 个 Draw。历史原始证据位于 `G:/work/github/MEgine/tmp/docs-artifacts/static-mesh-lod-group/subtask_81e1a308/`。

## 执行记录

- `python scripts/generate-static-mesh-lod.py` 退出 0。复核三档 GLB、sidecar 和索引指纹。LD-01～04 公式对账通过，合计 23 帧、25 个视图样本。日志为 `tmp/docs-artifacts/static-mesh-lod-group/task_6a27efd2/fixtures.log`。
- `cargo test --locked --offline -q -p me-asset --test static_mesh_lod_fixtures --message-format=short` 退出 0，1 通过、0 失败。原导入器保留各模型的全部索引及其顺序，三种网格均为单一静态不透明三角列表，三角面朝外且无退化，顶点均在参考球内。
- `cargo test --locked --offline -q -p me-scene --test lod_legacy41 --message-format=short` 退出 0，1 通过、0 失败。经 `ME_LOD_MESH_FINGERPRINT_OUTPUT` 输出的 `tmp/docs-artifacts/static-mesh-lod-group/task_6a27efd2/cube.bin` 与历史 Cube 的完整 SHA-256 一致。
- `npm run check:asset-meta` 退出 0，59 个资产，0 缺失、0 错误。新增三对 GLB sidecar 由上述 Python 命令逐字节复核。
- `git diff --cached --check` 退出 0。
- 待 Release 批次执行同提交 Editor／Player 的 LD-01～07 正式 DrawIndexed、CSM、冻结回放与旧档画面对照。依规格复跑 `crew-build -- python scripts/verify-static-mesh-lod.py --editor <Editor.exe> --player <Player.exe> --output tmp/docs-artifacts/static-mesh-lod`，并在 LD-04 以实际级联记录验证窄视口仍有主光提交。
