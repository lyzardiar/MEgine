# subtask_333e5b44：Canvas 渐变 Cook 诊断与三路像素复验

候选 e3eab3896336ebeae10256a1c6da6425d966b8b0，Windows x86_64 Release；候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/e3eab38/candidate.json` SHA-256 `1c8af5692051e5bc09426b82fa8a2cfc6ac31c6b6b68c05220277d569af5cfad`。证据目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_52e82d48/e3eab38/cook-diagnostic/`（以下记 D），原报告及候选未修改。

## 原样结果及诊断修正

- 母单 `runtime/replay-report.json` 记录原样 `me-cli.exe build runtime/cook-input --target windows --out runtime/cooked` 退出 1：`Max Page Size is 64 px; choose 2048 or 4096 px`，39 个 Cook 回放未执行。规则见 `crates/me-asset/src/sprite_atlas.rs:103`。原输入哈希 `31199e89e9ba0a1e3481c0c1b8016c32466914a48f45f0ad1756517f7b8c645a`（母单算法）。
- 仅复制到 D/input，图集 `max_page_size:64` 改 `2048`；该文件 SHA-256 由 `a0c9946f8c5262bf10e5aa559b8742722a09f39392b296afdda7de45ca2bb94d` 改为 `cacdba51841be50e30d6003ebf14bf2c04c35bee2ab39e919a1ab7c75eb20552`。首次诊断 Cook 报 Sprite GUID 冲突，输出见 D/cook.log（该次退出码未单独保存）。
- 只在副本中将 `assets/Samples.png.meta` GUID 从 `0b76e4f2-d494-50a3-aeef-e7d34dea27eb` 改为场景和图集引用的 `4ed9808a-15ff-5f02-85a0-1656f7d9af37`；该文件 SHA-256 从 `f82bb036661e83a20cc62965105d7d22f9a965978eeaacc6f12b1ddb49c794f7` 改为 `e712e0c5fcf58b51c50a25899a23d5d2e547c70de9159efd421fc393dac1591d`。这两项是夹具修正，原样 Cook 仍失败。
- 使用 `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/e3eab38/me-cli.exe build G:/work/github/MEgine/tmp/docs-artifacts/task_52e82d48/e3eab38/cook-diagnostic/input --target windows --out G:/work/github/MEgine/tmp/docs-artifacts/task_52e82d48/e3eab38/cook-diagnostic/cooked`，退出 0，见 D/cook2.log、D/cook2.exit。
- D/input 97 文件及 D/cooked 128 文件的逐文件 SHA-256 分别见 D/input-sha256.txt、D/cooked-sha256.txt。清单每行 `相对路径  SHA256\n`，按路径排序 UTF-8；清单本身 SHA-256 分别为 `a85c35cf4715a573fcd56bb2b848951c41cbc6cbeb7211f19f2769431414cc8e`、`ddf797bb5367e9b8d7b824857aabf35dafb8a527a6676f57b660cba5716d55db`。

## 无头回放及像素

同一修正输入分别运行候选 Editor Game、Player 源工程及 Player Cook；尺寸 192×96、Vulkan、固定帧，39 个场景各三路均退出 0。逐项完整命令、退出码与帧 SHA-256 见 D/source-replays.json、D/replays.json，复现脚本 D/source-replay.py、D/replay.py，日志和帧在各路线子目录。原母单源帧引用错误 GUID，显示断链图；不能与修正包直接作为同输入对比。

`python scripts/verify-canvas-image-linear-gradient.py --manifest G:/work/github/MEgine/tmp/docs-artifacts/task_52e82d48/e3eab38/cook-diagnostic/pixel-manifest.json` 退出 0。逐比较 ROI、最大通道差、差异像素数、首差坐标及越限结果见 D/pixels.jsonl（SHA-256 `86da03c65611920aa4ddd0c21bc51b7ad40c15d28c7bfb90f29dabd0e38c97c5`）。39 场景的三组整帧对拍各 39 项：最大 RGBA 差均 `[0,0,0,0]`，差异像素均 0，首差均无；透明场景按校验器规范仅比较 Alpha。

CIG-01 方向、反向、透明 Alpha、乘法及 CIG-03 硬裁剪共每路线 21 项独立公式比较：三路各最大差 `[1,0,1,0]`、差异像素 72、首差 `[8,8]`（实际 `[241,0,99,255]`，真值 `[240,0,99,255]`），均无超过 1 LSB 的差异。其余场景的 exact 探针以 Editor 帧为控制，只证明帧一致，不是独立公式真值。

## 未完成及风险

原样 Cook 失败须修复母单夹具并重验；该诊断不替代原样验收。CIG-02 的独立坐标/几何真值、CIG-03 软裁剪/模板/效果独立真值、CIG-04 事件与 CIG-05 序列化/Prefab 事务未在本次判定；场景回放退出 0 或三路相等不能证明这些规则通过。UE 项不在本子单像素范围。需要上游按规格补充相应独立判定。
