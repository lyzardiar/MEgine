# task_a4087fad · Canvas 内联精灵独立 Windows 包验收

## 候选与旧证据复核

按 [Canvas 内联精灵 §4～5](../designs/canvas-text-inline-sprites.md) 复用 `3e7508a9bcbc7b14d8e3747add2a7e09e01ba6b4`，Windows x64 MSVC Release，Rust 1.100.1。复核 Git 树、Cargo 清单和锁文件、构建日志、构建前后干净状态、目标配置，以及冻结 Editor／Player／CLI 的文件尺寸和 SHA-256。构建工作树已回收，源码状态依据冻结前后记录和可读取的 Git 对象核对。实际打包使用冻结 CLI 和同目录冻结 Player。

复核 `083da9a` 的 Cook、Build 退出码和日志指纹，以及旧包 34 个载荷文件。旧包输入和本轮共享 IS 夹具的 24 个文件逐字节一致，工具链、目标、Release 参数和配置指纹一致。两提交间 Player 和桥接代码有变更，随包 Player 指纹不同，因此以冻结候选重新 Cook 并发布独立包。新旧包六个 BIN、两份字体及图集页内容的 SHA-256 一致。图集代际目录、目录清单和包清单按本次实际生成路径登记。

## 实测

**IS-01～04 包内回放和 IS-06 正负证据通过。** 正例 Cook、Windows Build、包内 Player 和官方驱动均退出 `0`。AMD Radeon RX 6800 XT／Vulkan 上，320×180 与 640×360 共 24 个包内 BIN 检查点。官方驱动同时检查两档严格 Cook，计 26 个检查点。发布包共有 34 个载荷文件，启动清单指向 `assets/scenes/InlineMixed.mscene.bin`。构建输入移离原路径后运行，包内同时保留配套 RON，24 个原生检查点均登记实际加载的 `.mscene.bin` 及归档指纹。

| 用例 | 两档结果 |
| --- | --- |
| IS-01 | `A中 <sprite=coin>B` 的布局为 `61×24`。实边和透明孔像素符合真值，语义为 `A中 金币B`。 |
| IS-02 | 普通折行为 `61×48`，高图标行为 `61×31`，基线与图标盒符合真值。 |
| IS-03 | 透明孔只派发一次 `reward`，第二行分片外只点击父按钮一次，按下后裁出只派发一次 `ClippedOrMovedOut`。三个独立分支父按钮计数为 `0／1／0`。 |
| IS-04 | `alt` 清空后语义从 `中金币A` 变为 `中A`，像素保持一致。失效切片进入 `Missing` 并保留 `金币` 替代朗读，输入框及密码语义符合真值。 |
| IS-06 | 两档正例由随包 Player 取证，切片 `1` 实际命中页 `0`。独立 Cook 和 Windows Build 坏切片副本各退出 `1`，均定位 `InlineMixed` 实体 `21 (ProbeText)`、键 `coin`、切片 `1`。失败的 Build 未生成发布清单。 |

20 个 `Atlas` 检查点的采样页和证据副本均匹配发布页 `page-00.mcook` 的 SHA-256。与同源普通 Player 的 22 个共同检查点对账，度量、布局、语义和事件一致，像素采样最大通道差 `0 LSB`。正例包在回放前后逐文件指纹一致。

## 命令与产物

`$qa` 指主工作区 `tmp/docs-artifacts/canvas-text-inline-sprites`。从任务工作树执行，完整复跑使用新目录。

```powershell
crew-build -- python -B "$qa/verify-a4087fad.py" "$qa/a4087fad-repro"
crew-build -- python -B "$qa/verify-a4087fad.py" "$qa/a4087fad-r1" --reuse
```

驱动在受管队列调用冻结 `me-cli cook <隔离工程>`、`me-cli build <隔离工程> --target windows --out <独立包>`，再由正式 `capture-player --package` 入口运行随包程序 `--nographics --verify-inline-sprite-player ... --inline-sprite-package`。坏切片 Cook 由官方驱动在独立副本执行，Build 使用另一个 `InlineMixed` 副本。完整 argv、工作目录、退出码、输入及载荷指纹见最终回执。首轮驱动退出 `1`，原因是额外将配套 RON 的存在判为失败。以实际 BIN 归档及图集页取证重验后，驱动退出 `0`、零失败，复用了原始运行结果。

| 证据 | 路径 | SHA-256 |
| --- | --- | --- |
| 前置候选清单 | `testing-batches/canvas-text-inline-sprites/task_b2d047ea/release-3e7508a/candidate.json` | `98fc6554c29b80fa3663b3dde324e1f42e6f4a541d129f4f0ee74e51adbf7551` |
| 随包 Player | `$qa/a4087fad-r1/win/me-player.exe` | `02731f57a6d07c7e7549e0f4ea9129fe935529d2dbb5a03fcaa1ae18cd8e33d2` |
| 发布清单 | `$qa/a4087fad-r1/win/build-manifest.ron` | `490da058dcce9beb37e4e4d3fdf47dce10da552f60805ab163145b3ec3702a0b` |
| 发布图集页 | `$qa/a4087fad-r1/win/Library/Cache/sprite-atlas/generations/…/page-00.mcook` | `d8ef0c608a898f9474626936baabe90ee2fc6dbab24413de555e04b44b364283` |
| 最终回执 | `$qa/a4087fad-r1/acceptance.json` | `999e64d18503bfdcf0c269248aebec4fd5c0531e347f857523e64ef5d46ac7c7` |
| 原生 Player 报告 | `$qa/a4087fad-r1/proof/run/player-game-raw.json` | `224dcc9e27d07b6ffe71e1199c62ccb400ae434630c275fe35dc78aa8596b0f4` |
| 官方独立包回执 | `$qa/a4087fad-r1/proof/standalone.json` | `bc91f719c5cdc88a2602df28d6e484b6598a180b13bed43db1b383807903563a` |
| 坏切片 Cook 日志 | `$qa/a4087fad-r1/proof/bad-slice-cook.log` | `cf0d62117ddea117fe110341c69409ccb57bc8a70a976e30fff7442400649304` |
| 坏切片 Build 日志 | `$qa/a4087fad-r1/invalid-build.log` | `e25f9de10f7f16bc2fca9d94c79206a1e4050fdf6f2de5bc7d41c5142d8447de` |

本任务只提交验收记录。独立包、原始证据和脚本留在共享目录，供 `task_57e18577` 汇总。Editor／Player 完整 IS 对账由 `task_c7c42c8f` 接续。
