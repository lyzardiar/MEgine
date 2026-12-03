# task_42f7efa2 RuleTile 变体共享夹具验收

按 [变体规格 §5](../designs/tilemap-rule-tile-variant.md#5-editorplayer-共享夹具及真值) 复核子单 `3302dac0e129ed5c9675f5c435d0ebf148117fc5`，补齐正式色板、Sprite 侧车、图集和图集侧车。复核起点为 `cdd0b98`。

## 交叉复核与定级

| 项 | 结论 | 证据 |
| --- | --- | --- |
| P1 色板及图集缺件 | 已关闭。原创 128×16 RGBA，有 8 个 16×16 点采样切片，沿用地图的 GUID 和切片 ID。蓝、橙切片的黄标线覆盖本地 x=6～9、y=1～2。 | `assets/tilemap-rule-tile-variant/assets/{Textures,Atlases}/`，`assets_manifest.json` |
| 地图、真值与跨块输入 | 复核通过。Main 保持五格，Seam 含 `(-1,0)` 与 `(0,0)` 并以 `(32,0)` 为不受影响的远块。BaseOnly 为纯 A，Predicates 提供各谓词的正反对照。 | `assets/tilemap-rule-tile-variant/assets/scenes/`、`inputs.json`、`truth.json` |
| P2 隔离缺页输入 | 已关闭。从换页副本衍生的缺页用例可检查独立橙色图集，登记移除页 SHA-256 并保留 Cook 目录。实测发现的 Windows 长路径复制错误已修正。 | `tools/prepare_cases.py`、`tools/check_cases.py` |
| P1 Release 集成门禁 | 同一条门禁覆盖混铺、实际块及碰撞修订、Editor 作者操作和独立包闭包。冻结旧 Player 能加载纯 A，Main 在启动预检无法识别 V2，退出 1。等集成任务 `task_00181310` 按 §6 复跑真实 RV-01～07。 | `Main.log`、`Main.exit`。复跑命令见下。 |

## 本次执行

- `python -B assets/tilemap-rule-tile-variant/tools/check_swatches.py` 退出 0。逐像素核对 2048 RGBA 像素、8 切片、5 个中心及 4 个标线点。中心为 `(144,96)/(160,96)/(144,32)/(160,32)/(224,96)`，依次蓝／橙／橙／蓝／紫。旋转标线为 `(150,96)/(154,96)`，原向标线为 `(144,90)/(160,90)`。18 对资产和侧车的实际文件哈希与清单一致。
- `python -B assets/tilemap-rule-tile-variant/tools/prepare_cases.py --output tmp/docs-artifacts/tilemap-rule-tile-variant/task_42f7efa2-final-cases --case legal --case missing-orange --case missing-base --case wrong-base-guid --case missing-blue --case dormant-invalid --case atlas-repage` 和 `python -B assets/tilemap-rule-tile-variant/tools/check_cases.py tmp/docs-artifacts/tilemap-rule-tile-variant/task_42f7efa2-final-cases` 均退出 0，7 项通过。
- 冻结 `72995a9` Player 后台命令 `me-player.exe --project <legal/project> --scene assets/scenes/<BaseOnly 或 Main>.mscene.ron --headless-capture <PNG> --width 320 --height 180 --frames 0`。BaseOnly 退出 0，Vulkan 源切片路径下 `(144,96)/(160,96)` 实测蓝，`(150,96)/(154,96)` 实测黄。Main 退出 1，无 PNG，在 `(0,4)` 报 V2 的 GUID 未被旧 Tile 索引识别。冻结二进制的 SHA-256 已与其候选清单复算。
- `cargo test --locked --offline -q -p me-scene --test rule_tile_variant_fixture --message-format=short -- --nocapture` 退出 0，1 通过、0 失败，覆盖四个场景的格尺寸、碰撞组件、单元与 TileRef。
- `crew-build -- <72995a9 me-cli.exe> cook tmp/docs-artifacts/tilemap-rule-tile-variant/task_42f7efa2-real/atlas-repage/project` 退出 0，发布 3 个 atlas／3 页，包含旧 RuleTile atlas。移去独占橙色页的隔离副本生成和检查均退出 0。将同一 Cook 目录用于色板、图集与侧车字节相同的纯 A 探针，仅在该探针内将规则 10 改用橙片以实测回退。保留橙页与移除橙页两次 Player 抓帧均退出 0，日志依次为 `slice=5 mode=atlas` 与 `slice=5 mode=fallback`，橙中心及黄标线一致，320×180 整帧最大通道差为 0。
- `npm run check:asset-meta` 退出 0，69 个受检资产，0 缺失、0 错误。夹具原图、atlas 和变体侧车由夹具清单及脚本核验。

## 指纹与证据

- `VariantSwatches.png` SHA-256 `bca96a99bda550d0244279f4c3088eed42ed1cc2954952119f2155d8a36c9b4f`，初始 atlas RON SHA-256 `2bf1917de611c5bce53b65a9409816af6fb7dff27260c5259df0e46b0671ba64`，其余资产及侧车见 `assets_manifest.json`。
- 冻结旧 Player SHA-256 `2dd5d748c6a5796b01fe181ab00ad04305ebc415fbc66941722bc4d7af3bfd13`，旧 CLI SHA-256 `97e16cb361200d7c0e5efdab2f2a31a316953718b2418d4140ab76224ff2342e`。移除橙页 SHA-256 `3302a759c73405b5659c0fe69eab3c7807e4af0cdcbf7311e56eee8898e9b195`。
- 主工作区原始证据位于 `G:/work/github/MEgine/tmp/docs-artifacts/tilemap-rule-tile-variant/task_42f7efa2/`。7 个结构用例索引 `cases.json` SHA-256 `f021044db87504920a51c6ccc461ef9f78c02824b62239a0a2a9aa2491bd1003`。缺页输入回执 `missing-page-case.json` SHA-256 `ae65e45344785f70c89a10d503895836483e54f044a97ae48b5f849585854e0c`。图集复跑回执 `atlas-receipt.json` SHA-256 `5ac46d2b4f7059e8db0ac59f4a669986fb1f09c72fca86932625b65127473175`，含完整命令、退出码、逐帧指纹和削除页路径。
