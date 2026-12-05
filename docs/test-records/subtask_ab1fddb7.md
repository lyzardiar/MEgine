# subtask_ab1fddb7 · Editor 音频混音生产采样复核

- 复核基线 `2c8101bbbe9a7f8723dd3873168242b351f81431`，冻结候选 `42032195c1c0cb18da4ccb958fedec257546a3a6`，Windows MSVC x86_64 Release。候选清单 SHA-256 `4054e76d084946fb126a999bd9f106a3ae8d0d54b36202fc9758812ed1ff4902`；Editor SHA-256 `a6d96cef221ee5ff6cf60ffd6347c668a961c1195d727e72fff9141dd60447ed`。
- 检查 `docs/designs/audio-mixer-snapshots.md` §2～4、父单 `docs/test-records/task_88eebf1e.md`，证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_88eebf1e/` 的 `editor/receipt.json`、`editor/audio-mixer-editor.json`、`editor-pcm.log`、WAV 和 `evidence-sha256.json`。索引自身 SHA-256 `a55c8439348e821a7b260b5d14f74865f1f266ad60985a7d0cfbfc9e21c4cafa`；17 个相关条目逐个校验，0 不匹配。
- 复算命令：`python scripts/verify-audio-mixer-snapshots.py --editor G:/work/github/MEgine/tmp/docs-artifacts/task_88eebf1e/editor --player G:/work/github/MEgine/tmp/docs-artifacts/task_88eebf1e/player-release.wav`，退出码 0，MX-01～08 全通过；无重编或重跑宿主。

| 用例 | 实测判定 |
| --- | --- |
| MX-01 | 2400 帧，三级路由和叠加最大误差 2.26e-8，通过。 |
| MX-02 | 4000 帧，分组及 Master 静音恢复最大误差 2.26e-8，通过。 |
| MX-03 | 1600 帧，旧默认及缺组回退最大误差 2.98e-9，缺组告警 1 次，通过。 |
| MX-04 | 5600 帧，4800 帧过渡最大误差 3.68e-8，通过。 |
| MX-05 | 8000 帧，打断过渡最大误差 5.23e-8；左右最大跳变 9.12249088e-5 / 4.58657742e-5，均低于规格上界，通过。 |
| MX-06 | 115200 帧；左 W1/W2 RMS 0.201502/0.062966，比例 0.312485；右 0.201462/0.062962，比例 0.312527；`cached_bytes=0`、`underrun_count=0`，通过。 |
| MX-07 | Editor 9600 帧最大误差 2.26e-8；与留存 Player 样本差 0；二次 Play 首样本位模式 `0x3e800000/0x3ea3d70b`。Stop 后源及烘焙流均写打开并删除成功，场景干净，配置前后 SHA-256 相同，通过。 |
| MX-08 | 2400 帧，800 帧瞬切及 1600 帧末次命令生效，最大误差 2.26e-8，通过。 |

AMX-01 回执通过；`crates/me-editor/src/headless_audio_mixer.rs:164` 的探针断言无配置加载时无文件且场景干净，显式保存后重新加载与作者态一致。AMX-04 回执确认场景路由保存重开。AMX-09 与 MX-07 回执确认 Stop 文件释放；独立 WAV 对账确认二次 Play。以上为既有无头探针证据，不代表实体音频设备测试。父单记录与本次核对未发现不符或缺陷；无本范围待测项。
