# Canvas Image 渐变正式 Cook 夹具复测

按 [渐变规格 §5～6](../designs/canvas-image-linear-gradient-round3.md) 和前序回执 `ce220c5` 修正正式夹具。图集页尺寸改为 2048 px，图集及 17 个场景统一采用 `Samples.png.meta` 的既有 GUID。PNG、sidecar、切片 1／2／3 和参考像素及事件期望保留。生成器使用同一正式 GUID，回放的夹具检查校验页尺寸、图集条目和场景引用。

## 变更路径与快速检查

- `assets/canvas-image-gradient/assets/Samples.spriteatlas.ron` 和 `assets/canvas-image-gradient/assets/scenes/` 下 17 个含 Samples 引用的场景。
- `scripts/make-canvas-image-gradient-fixtures.py` 同步生成规则。`scripts/replay-canvas-image-gradient.py` 增加引用检查和任务产物根目录参数，Windows 包指纹覆盖图集长路径。
- `python scripts/replay-canvas-image-gradient.py --check-fixture` 退出 0，39 个夹具，SHA-256 `0d37c358a99442d912f44d25d9584ecaa2fe6c00150935af11d0f179ed5d133e`。用临时副本替换页尺寸、图集 GUID、场景 GUID 或场景切片 ID，4 项均被拒绝。生成器内存回放与 18 个修改后的资产文件及正式 PNG sidecar 字节一致。
- `npm run check:asset-meta` 退出 0，检查 152 个受支持资产，缺失、未跟踪、错误均为 0。夹具检查另覆盖全部正式夹具资产与 sidecar 配对。`git diff --cached --check` 退出 0。
- `python scripts/verify-canvas-image-linear-gradient.py --self-test` 退出 0，117 项比较通过，能检出注入的像素差。

## 定向复测命令

复用冻结 Windows x64 Release 候选 `71bcbdde3b31c468c9f19034010b547403ce791a`。候选清单 SHA-256 `529c5c5e0db42fced3b3c995e34d0120dee48433a7c00efbbe181ed974ba0757`。运行 Vulkan，192×96。像素用 F1，命中用各脚本的终止帧。

```powershell
$candidate = '71bcbdde3b31c468c9f19034010b547403ce791a'
$bin = 'G:/work/github/MEgine/tmp/shared-release-candidates/71bcbdde/task_a7a77bce'
$out = 'tmp/docs-artifacts/task_3ffa3395'
crew-build -- python scripts/replay-canvas-image-gradient.py --candidate $candidate --editor "$bin/me-editor.exe" --player "$bin/me-player.exe" --cli "$bin/me-cli.exe" --backend Vulkan --output-root $out --run-id cook-roi --case opaque --case alpha --case multiply --route editor-game --route player-source --route player-cook
python scripts/replay-canvas-image-gradient.py --candidate $candidate --editor "$bin/me-editor.exe" --player "$bin/me-player.exe" --backend Vulkan --output-root $out --run-id source-hits --case hit-disabled --case hit-zero --case hit-reverse --case hit-tint-effects --case hit-mask --case hit-clip --case hit-capture-edit --route editor-game --route player-source
python scripts/verify-canvas-image-linear-gradient.py --manifest "$out/71bcbdd/cook-roi/pixel-manifest.json" > "$out/71bcbdd/cook-roi/pixel-results.jsonl"
```

两次回放分别在 `tmp/docs-artifacts/task_3ffa3395/71bcbdd/cook-roi/` 和 `tmp/docs-artifacts/task_3ffa3395/71bcbdd/source-hits/` 写入 `replay-report.json`。报告保存每个子进程的命令与退出码。重跑时使用新的 `--run-id`，避免覆盖原始证据。

供 QA 使用的报告、帧、日志和已复核 Cook 包保存在 `G:/work/github/MEgine/tmp/docs-artifacts/task_3ffa3395/71bcbdd/`。

## 生产 Cook 与三路像素

- 冻结 CLI 的 Windows 生产打包退出 0。正式包包含 1 个图集目录条目、1 份图集清单和 1 个页数据文件。Cook 日志对 `prefab-variant` 的缺源对照报 `Removed.prefab.ron / MissingAsset`，生产包仍生成。
- 包 SHA-256 `e377370396fd1b4c64b5b83b97ab82f36c8f05ab0281223929ee4c7abf23b4ca`，文件清单见 `cook-roi/package-fingerprint.json`。原回放报告采集时 Windows 路径限制漏记图集清单与页数据。用长路径枚举补齐后，确认原 126 个条目哈希全部一致，登记 128 个包文件。Player 运行产生的 `Library/.project-active.lock` 从包清单排除。
- 回放退出 0，Cook 加 9 路抓帧共 10 路通过。对 `opaque`、`alpha`、`multiply` 的 Editor Game 源、Player 源、Player Cook 执行像素校验，退出 0，66 项通过。9 项全帧两两比较的最大 RGBA 差为 `[0,0,0,0]`，差异像素为 0。原首差 ROI 在 Player Cook 也实测 `(241,0,99,255)`，区域最大 RGBA 差 `[1,0,1,0]`，超限像素为 0。
- `cook-roi/replay-report.json` SHA-256 `8f6537e1617e1d9219b7590e617e40b30afe3d4be981f64efc61665bea0ccf12`。`cook-roi/pixel-results.jsonl` SHA-256 `527178081c7cd6d3f6054aeabde5f8b7314043d6a9c3fdaff0d9f64571bf9db5`。

## 七组源端命中

回放退出 0，Editor Game 源和 Player 源各 7 路均退出 0。62 对指针事件逐字段相同，点击序列符合预期，取消事件均为 0。报告 SHA-256 `c5f8e2cf08aca4e72679611328077b9c2cc392cc28feba8d36e1ebb61f52fea8`。复核时按夹具取两端 `runs[].events[].pointer[]` 展平比较。

| 夹具 | 终止帧 | 双端点击接收者 |
| --- | --- | --- |
| `hit-disabled`、`hit-zero`、`hit-reverse`、`hit-tint-effects`、`hit-mask` | F1 | Top, Under, Top, Top, Under |
| `hit-clip` | F1 | Top, Under, Under, Under, Under |
| `hit-capture-edit` | F2 | Top 恰好 1 次，Under 0 次 |

## 原首差源端复测

用上文源命中命令的同一候选与两条路线，将 `--run-id` 改为 `first-roi-source`，只传 `--case opaque`。回放与独立 ROI 对账均退出 0。F1 白纹理水平正向 ROI 为 `[56,8,4,4]`。Editor Game 源与 Player 源在原首差点 `(56,8)` 均为 `(241,0,99,255)`，规格为 `(240,0,99,255)`。两端各自的 ROI 最大 RGBA 差均为 `[1,0,1,0]`，超限像素均为 0。证据位于 `tmp/docs-artifacts/task_3ffa3395/71bcbdd/first-roi-source/first-roi.json`，SHA-256 `d01160f828718033012ce1a149a85afcc83a16c6f9075f675022c1c076fe7df4`。

## 待批次验证

完整 CIG-01～05 和 CIG-UE-01～02 矩阵交原 QA 单 `task_52e82d48`，含 Scene 同投影、模板与深度、Prefab 事务、两档视觉复审及跨包定向回归。
