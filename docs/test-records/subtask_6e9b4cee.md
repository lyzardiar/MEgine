# subtask_6e9b4cee：音频混音 Player 与 Cook 复核

- 范围：`docs/designs/audio-mixer-snapshots.md` §3～4；父单记录提交 `2c8101bbbe9a7f8723dd3873168242b351f81431`；候选 `42032195c1c0cb18da4ccb958fedec257546a3a6`，Windows x86_64 Release。
- 证据根：`G:/work/github/MEgine/tmp/docs-artifacts/task_88eebf1e/`；冻结清单：`G:/work/github/MEgine/tmp/shared-release-candidates/4203219/candidate.json`。不重编、不重打包。
- 包内 Player：`package-release.json` 留存 SHA-256 `95326c9a535436a61e8ffac503737def60ae21aef476c33e86669fd18a43521e`，等于冻结清单；`Get-FileHash` 实测冻结可执行文件同值。包内副本已按父单记录清理，因此无法对已删除文件重新计算哈希，该项依据留存回执。
- MX-07：独立 Python 解析 `editor/mx07.wav` 与 `player-release.wav` 的 RIFF 格式及 Float32 立体声 48 kHz 数据；各 9600 帧，19200 个有限样本，最大绝对差 0（门限 1e-6），两文件 SHA-256 均为 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`；检查退出码 0。
- Cook 坏档：`cook-corrupt.json` 退出 3，`cook-corrupt.log` 为 `AudioMixerPreflightFailed / InvalidAudioMixerRon`；`gate-corrupt.json` 记录源文件未变且输出目录未创建。高版本：`cook-newer.json` 退出 3，日志为 `AudioMixerPreflightFailed / UnsupportedAudioMixerSchema: 99`；`gate-newer.json` 同样记录源文件未变且输出目录未创建。
- 无配置旧工程：`cook-legacy.json`、`player-legacy.json` 均记录退出 0；Cook 日志显示包构建成功，Player 日志为空。独立解析 `player-legacy.wav` 9600 帧，相对左右声道 0.5 / 0.4 的最大误差为 0 / 5.960464455334602e-9，与 `legacy-check.json` 一致；源文件未变和无配置包由留存回执及父单记录支持，已清理包不能重新检查。
- 证据索引 `evidence-sha256.json` 实测 SHA-256 `a55c8439348e821a7b260b5d14f74865f1f266ad60985a7d0cfbfc9e21c4cafa`。本范围未发现与父单记录不符项。以上是现有证据复核，并非重新运行 Cook 或 Player；无额外待测项。
