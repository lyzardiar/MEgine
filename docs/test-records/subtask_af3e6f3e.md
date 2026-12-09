# subtask_af3e6f3e：RawImage 旧画面与命中对拍

结论：22 路画面与输入对拍通过。比较范围为本任务指定的基线场景；RT 的其他生命周期及输入隔离不在本次对拍范围。

- 候选：`d3eace03257aa37a5fb7676635852658fc1b6959`，Release，Windows x86_64，Vulkan。
- 基线：`687b5826e6efadbd7a272fbf12f59a2323f3e9a4`；与父提交 `53c65b5` 的 Git 差异仅为测试记录。
- 输入素材 SHA-256：`0d37c358a99442d912f44d25d9584ecaa2fe6c00150935af11d0f179ed5d133e`，两侧一致。
- Editor SHA-256：`2f8c0bec0476b2ff35314e344f3ddeead8fc0794a3697bf3621aaab3b04c9ada`；Player SHA-256：`f2f97f1ea5f08d99f462f4d0d308c6893d8c83438dd04a063ca4f8a5cda7d64a`。
- 候选回放：`crew-build -- python scripts/replay-canvas-image-gradient.py --candidate d3eace03257aa37a5fb7676635852658fc1b6959 --editor G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0/me-player.exe --output-root G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/legacy --run-id baseline-compare --backend Vulkan --route editor-game --route player-source --case opaque --case coordinates --case coordinates-control --case render-texture --case hard-clip --case soft-clip --case hit-zero --case hit-mask --case hit-clip --case legacy-ron --case legacy-bin`；退出码 0，22 路均成功。
- 对拍：`python G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/legacy/d3eace0/baseline-compare/compare.py`；退出码 0。逐像素比较 RGBA；按顺序比较 pointer 命中和 clicks，并比较完整 events。Player 点击结果也包含在完整 pointer 事件中。
- 证据目录：`G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/legacy/d3eace0/baseline-compare/`；`comparison.json` SHA-256：`8ee66184231cf4ca56d19e4645c3aa913d1f5fe011c51bb330567332801f7081`。

| 路径 / 场景 | 基线帧 SHA-256 | 候选帧 SHA-256 | RGBA 最大差 | 命中 / 点击差 |
|---|---|---|---|---|
| editor-game / opaque | `5bf19340506628cdd0186c3026c52df0ff4b28039d30b978ff020c3856281aff` | `5bf19340506628cdd0186c3026c52df0ff4b28039d30b978ff020c3856281aff` | [0, 0, 0, 0] | 0 / 0 |
| player-source / opaque | `5bf19340506628cdd0186c3026c52df0ff4b28039d30b978ff020c3856281aff` | `5bf19340506628cdd0186c3026c52df0ff4b28039d30b978ff020c3856281aff` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / coordinates | `65768069e5427d48546f71f1d7efa52d29a0622cc5b20163efcabe04b3fa4982` | `65768069e5427d48546f71f1d7efa52d29a0622cc5b20163efcabe04b3fa4982` | [0, 0, 0, 0] | 0 / 0 |
| player-source / coordinates | `65768069e5427d48546f71f1d7efa52d29a0622cc5b20163efcabe04b3fa4982` | `65768069e5427d48546f71f1d7efa52d29a0622cc5b20163efcabe04b3fa4982` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / coordinates-control | `54e8eccd2222485c2a1a5ad9624232728d54c6d6e909fff048eaac193dd15fca` | `54e8eccd2222485c2a1a5ad9624232728d54c6d6e909fff048eaac193dd15fca` | [0, 0, 0, 0] | 0 / 0 |
| player-source / coordinates-control | `54e8eccd2222485c2a1a5ad9624232728d54c6d6e909fff048eaac193dd15fca` | `54e8eccd2222485c2a1a5ad9624232728d54c6d6e909fff048eaac193dd15fca` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / render-texture | `57d89af4f867bd3f3764fa078ceb09a36012c40e0a42b2a0b948472796ad22e1` | `57d89af4f867bd3f3764fa078ceb09a36012c40e0a42b2a0b948472796ad22e1` | [0, 0, 0, 0] | 0 / 0 |
| player-source / render-texture | `57d89af4f867bd3f3764fa078ceb09a36012c40e0a42b2a0b948472796ad22e1` | `57d89af4f867bd3f3764fa078ceb09a36012c40e0a42b2a0b948472796ad22e1` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / hard-clip | `006be7bef95be1b7b7e91f816b8b1692a7c4f0de7d210d4df3b7f37418dd7353` | `006be7bef95be1b7b7e91f816b8b1692a7c4f0de7d210d4df3b7f37418dd7353` | [0, 0, 0, 0] | 0 / 0 |
| player-source / hard-clip | `006be7bef95be1b7b7e91f816b8b1692a7c4f0de7d210d4df3b7f37418dd7353` | `006be7bef95be1b7b7e91f816b8b1692a7c4f0de7d210d4df3b7f37418dd7353` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / soft-clip | `e6d49c0e370458cccba5268d9faa79b9a18d6c40023d06feeccf0419fd944ea6` | `e6d49c0e370458cccba5268d9faa79b9a18d6c40023d06feeccf0419fd944ea6` | [0, 0, 0, 0] | 0 / 0 |
| player-source / soft-clip | `e6d49c0e370458cccba5268d9faa79b9a18d6c40023d06feeccf0419fd944ea6` | `e6d49c0e370458cccba5268d9faa79b9a18d6c40023d06feeccf0419fd944ea6` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / hit-zero | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | [0, 0, 0, 0] | 0 / 0 |
| player-source / hit-zero | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / hit-mask | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | [0, 0, 0, 0] | 0 / 0 |
| player-source / hit-mask | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / hit-clip | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | [0, 0, 0, 0] | 0 / 0 |
| player-source / hit-clip | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | `f587c10a5ae8955800a99b733ee56ce69ee040e3c2dbf8c2975ad89b8f4023a8` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / legacy-ron | `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f` | `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f` | [0, 0, 0, 0] | 0 / 0 |
| player-source / legacy-ron | `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f` | `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f` | [0, 0, 0, 0] | 0 / 0 |
| editor-game / legacy-bin | `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f` | `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f` | [0, 0, 0, 0] | 0 / 0 |
| player-source / legacy-bin | `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f` | `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f` | [0, 0, 0, 0] | 0 / 0 |

未执行：RI-06 其他 RT 生命周期与离屏输入隔离用例，本单只覆盖指定 RT 消费图及基线输入。无代码或资产变更。
