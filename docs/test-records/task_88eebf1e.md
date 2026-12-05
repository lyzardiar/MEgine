# task_88eebf1e · 音频混音 Release 生产验收

## 候选和验证范围

- 启动验收时的主干基线为 `origin/rewrite/v2@116d9ad4ba87b56b00a2465451a80275605c6e75`。复用同批冻结候选 `42032195c1c0cb18da4ccb958fedec257546a3a6`。在基线执行 `git diff --exit-code 4203219 HEAD -- . ':(exclude)docs/**'` 退出 0，差异仅涉及文档。运行时 `4562b39`、Editor `fc6d92b`、夹具 `aba0e92` 均为基线祖先。验收期间主干推进到 `778d8a9`，所见差分为虚拟相机、输入映射和 Player 测试断言，结果绑定本次冻结候选。
- 使用 `G:/work/github/MEgine/tmp/shared-release-candidates/4203219/candidate.json`。清单 SHA-256 为 `4054e76d084946fb126a999bd9f106a3ae8d0d54b36202fc9758812ed1ff4902`，锁文件 SHA-256 为 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。候选记录 Windows MSVC x86_64 Release，经受管共享 `target/` 构建，退出 0。本单在队列中取消了尚未启动的重复编译。
- 核查 `docs/designs/audio-mixer-snapshots.md` §2～4、`assets/audio-mixer-snapshots/`、`scripts/verify-audio-mixer-snapshots.py` 及其合成回归。原始证据根为主工作区 `tmp/docs-artifacts/task_88eebf1e/`。本提交仅新增本记录。

| 冻结目录内产物 | SHA-256 |
| --- | --- |
| `me-editor.exe` | `a6d96cef221ee5ff6cf60ffd6347c668a961c1195d727e72fff9141dd60447ed` |
| `me-player.exe` | `95326c9a535436a61e8ffac503737def60ae21aef476c33e86669fd18a43521e` |
| `me-cli.exe` | `40a996e6d68a79e19a530405b34a3731bd2df3228ecde42066d14e379b34c9b1` |

## 命令与退出码

实际参数见证据根的同名 JSON。以下 `<候选>` 是冻结目录，`<证据>` 是运行工作树内的 `tmp/docs-artifacts/task_88eebf1e/`。Cook 使用夹具副本隔离导入缓存及损坏配置。

| 范围 | 命令 | 退出码 |
| --- | --- | --- |
| Editor AMX 与生产采样 | `<候选>/me-editor.exe --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer <证据>/editor` | 0 |
| 正式 Windows Cook | `crew-build -- <候选>/me-cli.exe build <证据>/fixture-release --target windows --out <证据>/pkg-release` | 0 |
| 坏档 Cook 门禁 | `crew-build -- <候选>/me-cli.exe build <证据>/fixture-corrupt --target windows --out <证据>/pkg-corrupt` | 3，预期拒绝 |
| 高版本 Cook 门禁 | `crew-build -- <候选>/me-cli.exe build <证据>/fixture-newer --target windows --out <证据>/pkg-newer` | 3，预期拒绝 |
| 无配置旧工程 Cook | `crew-build -- <候选>/me-cli.exe build <证据>/fixture-legacy --target windows --out <证据>/pkg-legacy` | 0 |
| 包内 Player | `<证据>/pkg-release/me-player.exe --project <证据>/pkg-release --nographics --frames 12 --headless-audio-capture <证据>/player-release.wav` | 0 |
| 旧工程包内 Player | `<证据>/pkg-legacy/me-player.exe --project <证据>/pkg-legacy --nographics --frames 12 --headless-audio-capture <证据>/player-legacy.wav` | 0 |
| 生产对账 | `python scripts/verify-audio-mixer-snapshots.py --editor <证据>/editor --player <证据>/player-release.wav` | 0，MX-01～08 全通过 |
| 对账器合成回归 | `python -B scripts/test-verify-audio-mixer-snapshots.py` | 0，11/11 |

## 生产实测

| 用例 | 采样和独立对账结果 |
| --- | --- |
| MX-01 | 2,400 帧，三级增益与双源叠加最大误差 `2.26e-8`。 |
| MX-02 | 4,000 帧，父组和 Master 静音、解除静音通过，最大误差 `2.26e-8`。 |
| MX-03 | 1,600 帧，旧默认走 Sfx，缺组回退 Master 并去重告警 1 次，最大误差 `2.98e-9`。 |
| MX-04 | 5,600 帧，4,800 采样帧定时过渡通过，最大误差 `3.68e-8`。 |
| MX-05 | 8,000 帧，打断重插值最大误差 `5.23e-8`，左右声道最大相邻跳变分别为 `9.12249088e-5`、`4.58657742e-5`。 |
| MX-06 | 115,200 帧，左声道 RMS `0.201502 → 0.062966`，比例 `0.312485`。右声道 RMS `0.201462 → 0.062962`，比例 `0.312527`。左右声道比例均在 `0.3125 ± 0.010` 内，真实解码计数 `cached_bytes=0`、`underrun_count=0`。 |
| MX-07 | Editor 与包内 Player 分别采集 9,600 帧，逐样本最大绝对差 `0`，两端各自对真值最大误差 `2.26e-8`。二次 Play 首样本位模式为 `0x3e800000 / 0x3ea3d70b`。Stop 后源 OGG 与 Cooked 流文件均立即独占写开并删除，`scene_dirty=false`，混音配置 SHA-256 前后一致。 |
| MX-08 | 2,400 帧，零时长在第 800 帧生效，第 1,600 帧同帧仲裁采用末条命令，最大误差 `2.26e-8`。 |

AMX 11/11。AMX-01 的旧工程无配置打开保持无文件、场景干净，首次显式保存后重开配置一致。AMX-04 保存并重开场景后保留路由绑定，重绑和删除撤销通过。AMX-10 的坏档、环路和高版配置均触发 Editor 写锁。证据为 `editor/audio-mixer-editor.json`、`editor/receipt.json`、九个 Float32 WAV 与独立 Editor 对账 `editor-pcm.log`。

正式包从 `scenes/MixerVerify.mscene.bin` 启动，配置与输入文件逐字节一致。包内 `pkg-release/me-player.exe` 的 SHA-256 为 `95326c9a535436a61e8ffac503737def60ae21aef476c33e86669fd18a43521e`，与冻结 Player 一致。两端 MX-07 WAV 的 SHA-256 均为 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`。保留 `manifest-release.ron`、`package-release.json`、`player-release.wav` 与 `verify.log`。对账日志 SHA-256 为 `346557c300d20df2f332467e77c54bc67f94ae1d5415be926b4be3e89397d5fe`。

坏档副本的 `AudioMixer.ron` 为 `invalid RON`，CLI 报 `AudioMixerPreflightFailed / InvalidAudioMixerRon`。高版本副本设为 `schema_version: 99`，CLI 报 `AudioMixerPreflightFailed / UnsupportedAudioMixerSchema` 并注明 `99`。两次均退出 3、源文件指纹不变、输出目录未创建。见 `cook-corrupt.log`、`cook-newer.log` 及 `gate-*.json`。

旧工程副本省略 `AudioMixer.ron` 和场景音源的 `output_group`，保留旧 `bus` 字段。Cook 与 Player 均退出 0，构建包未创建混音配置，旧场景源文件指纹保持一致。Player 的 9,600 帧全部符合内置默认混音 `(+0.50, +0.40)`，左右声道最大误差分别为 `0`、`5.96e-9`。见 `manifest-legacy.ron`、`legacy-check.json`、`player-legacy.wav`。运行后清理了两个包内的临时 Player 副本，留存包清单、可执行文件指纹及采样。证据索引 `evidence-sha256.json` 的 SHA-256 为 `a55c8439348e821a7b260b5d14f74865f1f266ad60985a7d0cfbfc9e21c4cafa`。

本单矩阵全部执行，通过项无待重测。验证使用无设备路径，未纳入实体声卡热拔插。

## 最新主干候选复验（返工）

- 验收基线 `origin/rewrite/v2@50f0525099873a342b5306f9da00a55a63283af2`；工作树 HEAD `c23d11b512fb7c62e4806f72e7d995022f93180c` 与该主干除文档外无差异。锁文件 SHA-256 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。
- 组合冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/50f0525-audio/candidate.json`，SHA-256 `ee3eb6767a345c8c976bc9c9c6427272126dcd52bff275fd240e030d2bb0bcab`，Windows x86_64 MSVC Release。Editor 来自同 SHA 候选 `50f0525`；Player 与 CLI 来自 `4da3040c1008a8fc3371a42553e76da9575c8612`，两版本非文档差异仅为 `crates/me-editor/src/headless_canvas.rs` 和 `crates/me-editor/src/headless_canvas/sprite_swap.rs`，Player、CLI 与其共享依赖源码及锁文件未变。各来源构建成功，故复用二进制，无重复 Release 编译。尝试单独构建 CLI 时发现可复用候选，排队中取消，未将该取消计作构建成功。
- Editor SHA-256 `0b67421003513bdb29656af651dfcd4dc543dd1865f50ee555d23cfbe4a48e11`；Player 和包内 Player 均为 `9d21d332f4a9ede2da44980818779bd9e3234eeeb773fe9ddf831a420abdf789`；CLI 为 `36ea1e400e59c886cdd00d79cf3edb7557cdc5d84d36fba93b5ea3c5678452de`。
- 原始回执复制到 `G:/work/github/MEgine/tmp/docs-artifacts/task_88eebf1e-50f0525/`；实际运行在本工作树 `tmp/docs-artifacts/task_88eebf1e-50f0525/`，大体积 Cook 包及夹具副本不留存。`run-audio-qa.py` 的 `editor`、`pack`、`verify` 模式分别以候选目录为参数执行，退出均为 0；Cook 均通过 `crew-build -- <候选>/me-cli.exe build ...` 排队运行。首次 Editor 尝试使用主工作区输出路径被入口拒绝、退出 1，改用本工作树 tmp 后退出 0。
- AMX-01～11 全通过。正式 Cook、包内 Player 和旧工程 Cook／Player 均退出 0；坏档及 schema 99 的 Cook 均按预期退出 3，诊断及源文件不变、无输出目录检查通过。旧工程左／右最大误差 `0 / 5.960464455334602e-9`，旧源文件不变。
- `python scripts/verify-audio-mixer-snapshots.py --editor <本工作树证据>/editor --player <本工作树证据>/player-release.wav` 等价的脚本 verify 模式退出 0，MX-01～08 全通过。MX-01～05、08 最大逐样本误差分别为 `2.26e-8, 2.26e-8, 2.98e-9, 3.68e-8, 5.23e-8, 2.26e-8`；MX-05 左右跳变 `9.12249088e-5 / 4.58657742e-5`。MX-06 左右 RMS 衰减比 `0.312485 / 0.312527`，均符合 `0.3125 ± 0.010`，真实 `cached_bytes=0`、`underrun_count=0`。MX-07 双端各 9600 帧，最大绝对差 0；二次 Play 首帧正确，场景不脏、配置哈希不变，源流和烘焙流 Stop 后均可写开并删除。双端 WAV SHA-256 均为 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`；对账日志 SHA-256 `346557c300d20df2f332467e77c54bc67f94ae1d5415be926b4be3e89397d5fe`。
- 本矩阵无失败项及待测项；实体声卡热拔插不在本次无设备验收范围。
