# subtask_f155aa46：RawImage Cook 与隔离 Player

候选 `dd83e6e75e0274277c3a730a3c8a313e1b3085e7`，Windows MSVC Release；候选清单位于 `G:/work/github/MEgine/tmp/shared-release-candidates/dd83e6e/candidate.json`。CLI SHA-256 `b47494680e8e54437ba2fe5fe0bb834ebe867fc0e60c6a38c5c71cbaa2f6c118`；Player SHA-256 `bad7d37c45de13a7ac5eb675173b2e60e17fed9187573f2c15c4fa3f9a596846`，实测均与清单一致。

证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_629eedce/cook/`。命令中的 `<root>` 即该目录，`<cli>` 和 `<player>` 为候选清单中对应 exe 路径。

- `crew-build -- python scripts/replay-canvas-raw-image.py --cli <cli> --out <root>`：退出 0。三种身份各一份载荷，重复引用去重；诱饵和关闭场景不在索引，五个源 PNG 不在包内。载荷均位于 `package/Library/RawImage/`：`70d5b813-406f-4ca9-9d01-42815b99c812.mcook`（Prefab）、`70d5b813-406f-4ca9-9d01-42815b99c813.mcook`（物化覆盖）、`70d5b813-406f-4ca9-9d01-42815b99c911.mcook`（direct）。三者内容相同，各自 SHA-256 均为 `d9da5b5230f6690c1a2bb90058d13e44a116e3971d6d121e2165e73602aa6fd5`。
- 四个单场景拒绝输入以 `crew-build -- <cli> build <root>/invalid/<case> --target windows --out <root>/rejected-managed/<case>` 复测均退出 1：`missing` 为 Missing Texture or sidecar；`bad-sidecar` 为 Missing Texture（GUID）；`wrong-type` 为 Unsupported Texture，要求 TextureColor；`bad-uv` 为 invalid UV Rect。完整诊断在 `invalid/*-managed.log`。坏侧车实际诊断为缺失纹理，记录此事实。
- 对 `--scale 1` 和 `--scale 2` 分别执行 `crew-build -- python scripts/replay-canvas-raw-image.py --player <player> --project <root>/package --out <root>/replay-<scale>x --scale <scale> --case full --case local --case tint --case none --case mask --case mask-alpha --case mask-transparent --case mask-raycast-off --case mask-group-off --case soft`：均退出 0，各 10 帧、39 采样点；78 点最大 RGBA 误差 0，非零差采样点 0。仅对这些探针作差，非全帧差分。指标见 `pixel-metrics.json`，帧与回执见 `replay-1x/player/`、`replay-2x/player/`。
- 遮罩正常、透明和半透明时命中序列为 Raw、Under、Under；关闭 Raycast Target 或 blocks_raycasts 后为 Under、Under、Under。软边额外用 `soft-hit-1x.ron`、`soft-hit-2x.ron` 对隔离包无头运行 Player，退出 0，两档分别在 (44.5,56.5)、(88.5,112.5) 命中 Raw；命令参数及结果见 `soft-hit-*x.log` 和 RON。
- 后端回执：AMD Radeon RX 6800 XT，Vulkan，驱动 26.11.2；尺寸 320×180 和 640×360，捕获 step 4/4。详见各 `host.log` 和 `debug/`。

范围仅限 RI-08 的 Cook 与隔离 Player 及 RI-01/02/04 探针；Editor／源工程 Player 的三路全帧差分由主管汇总。未发现此范围内的验收失败。
