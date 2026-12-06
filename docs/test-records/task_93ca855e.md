# 音频混音共享 Release 验收

核对 [界面规格](../designs/audio-mixer-snapshots-ue.md) §4.3、§5 和 [采样规格](../designs/audio-mixer-snapshots.md) §4.2。候选供 `task_a7e4fc46` 复审。本单提交仅包含本记录。

## 冻结候选

- 远端 `rewrite/v2` 与构建前干净工作树均为 `3c8c9e6467cc40647bfe9e9b5a4ddf9c1fc86f16`。`git merge-base --is-ancestor ca1fbf5de7a8e3429da34109d602600e801bf266 3c8c9e6`、`git diff --check 3a86b3c..3c8c9e6` 均退出 0。
- 冻结后的远端复查为 `d7ee032093ef11ae28c6836e362b32498f48ca17`，含其他批次的动画夹具及 Editor 源码变更。本记录的实测范围为音频批次集成点 `3c8c9e6`。
- Windows x86_64 MSVC，Release。锁文件 SHA-256 为 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。旧组合候选 `50f0525-audio` 的锁文件相同，本批 Editor 和共享 `me-audio` 源码已变动。核对共享清单未发现适用的冻结产物。
- `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 复用主工作区 `target/`，退出 0，Cargo 报告用时 12m 13s。首次带 `--target` 的命令在排队期间取消，以使用本机 Release 缓存。第一次冻结脚本在写清单时因 PowerShell 布尔值语法退出 1，从已经逐文件比对过 SHA-256 的暂存副本完成发布，未重新编译。
- 路径 `G:/work/github/MEgine/tmp/shared-release-candidates/3c8c9e6/`。其中 `candidate.json` SHA-256 为 `d2c99a1b09189c644b5781c4e8437c9af5bf72c3537ee9d76097d76bc8f1bab9`。

| 冻结产物 | SHA-256 | 大小（字节） |
| --- | --- | ---: |
| `me-editor.exe` | `b4fc52d48befb6ed5d4c1876b3c19587907dde109d3c372c5017d1be71a893ef` | 100096000 |
| `me-player.exe` | `d268f5e3c28d3a7f73b56f5cd9be90e9daf8930e3fa8846ff027c2f6d26f9140` | 61978624 |
| `me-cli.exe` | `711c57890793f284f20f22edd6e7c063c15d90c430f20323dbc9595fa3556d2e` | 48805888 |

## 无头验证

下表的 `<候选>` 指冻结目录，`<运行目录>` 指任务工作树中的 `tmp/docs-artifacts/task_93ca855e/`。原始证据同步至 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/`。复用上次的 `run-audio-qa.py` 驱动，先逐个校验冻结产物，Cook 在独立夹具副本中通过受管队列执行。

| 检查 | 命令 | 退出码／证据 |
| --- | --- | --- |
| Editor AMX 与生产采样 | `<候选>/me-editor.exe --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer <运行目录>/editor` | 0，`editor.json`、`editor.log`、`editor/audio-mixer-editor.json`、`editor/receipt.json` |
| 正式 Windows Cook | `crew-build -- <候选>/me-cli.exe build <运行目录>/fixture-release --target windows --out <运行目录>/pkg-release` | 0，`cook-release.json`、`cook-release.log`、`package-release.json`、`manifest-release.ron` |
| 包内 Player | `<运行目录>/pkg-release/me-player.exe --project <运行目录>/pkg-release --nographics --frames 12 --headless-audio-capture <运行目录>/player-release.wav` | 0，`player-release.json`、`player-release.wav` |
| 双端与独立真值对账 | `python scripts/verify-audio-mixer-snapshots.py --editor <运行目录>/editor --player <运行目录>/player-release.wav` | 0，`verify.json`、`verify.log` |
| 对账脚本自测 | `python -B scripts/test-verify-audio-mixer-snapshots.py` | 0，11/11，`verifier-unit.log` |

Editor 探针 AMX-01～11 共 11 项通过，MX-01～08 的 Editor 生产采样均已通过入口内校验。合入版回执指纹分别为 `61da5f0e29a45fa2bddcbad819217cb2ed0ff721da894bd5e4d5affd7de5245e`（AMX）和 `add500e298a4e7e0b6ed59557d344939b838925c2d9fd596610dba576bea87b3`（MX）。

| 用例 | 当前候选实测 |
| --- | --- |
| AMX-01～03 | 旧项目显式建档、循环与深度门控、三级增益、推子拖动和取消的撤销边界、静音和独奏通过 |
| AMX-04～05 | 失效组回退、场景重新载入、实际试听 PCM、试听抢占、暂停与单步通过 |
| AMX-06～09 | 定时过渡、半途打断、运行期流换轨、Play／Stop 还原和文件释放通过 |
| AMX-10 Editor | 语法坏档、环路和过高版本的 Editor 检查通过 |
| AMX-11 V1 | 200 px Inspector 有 184 px 内容宽度，长失效组名和 Master 回退完整。层级拾取、搜索、键盘提交和 Escape 焦点恢复通过，重绑和恢复默认 Sfx 各一笔场景撤销 |
| AMX-11 V2 | 560／300 px 条带 Out 与串联路径通过，路径增益为 0.500（−6.02 dB）。Master 固定，环路及超深候选不可选，调父一笔 Mixer 撤销 |
| AMX-11 V3 | 播放中的渲染状态显示 `Default → CombatFocus`、Linear、Paused、1 个语音、Solo-Muted、Pass-Thru。模拟设备失效后进度保持 50%，单步 800 帧后显示 52%，进度填充高 3 px |
| AMX-11 三档几何 | Mixer 560／300／200 px 分别通过 60／45／42 个按钮及正反焦点环；200 px Inspector 覆盖 9 个按钮和 6 个拾取器焦点位置。合计 750 次装饰节点中心和边缘命中。窄栏裁切与键盘滚动显露通过 |

三档几何回执已留存。冻结版本的音频验收入口只写布局／输入回执和 PCM，通用 `--capture-editor` 入口没有装入该混音夹具及停靠状态的参数。三档整窗图像待离屏取证。

| 真值用例 | 实际结果 |
| --- | --- |
| MX-01／02／03 | 全通过。最大逐样本误差分别为 `2.26e-8`、`2.26e-8`、`2.98e-9`；MX-03 回退告警为 1 次 |
| MX-04 | 通过。5,600 帧定时过渡，最大误差 `3.68e-8` |
| MX-05 | 通过。8,000 帧半途打断，最大误差 `5.23e-8`，左右声道相邻样本最大跳变 `9.12249088e-5`／`4.58657742e-5`，均低于 `1.5e-4` |
| MX-06 | 通过。115,200 帧，左右 RMS 衰减比分别为 `0.312485`、`0.312527`，满足 `0.3125 ± 0.010`。流缓存字节与 underrun 均为 0 |
| MX-07 | 通过。同候选双端各 9,600 帧，最大绝对差 0。二次 Play 首帧为 `(+0.25, +0.32000002)`。场景干净，配置 SHA-256 不变，源流与烘焙流均能写打开并删除 |
| MX-08 | 通过。2,400 帧覆盖瞬切和同帧仲裁，最大误差 `2.26e-8` |

Windows 包清单启动项为烘焙场景 `scenes/MixerVerify.mscene.bin`，包内混音配置与夹具一致，包内 Player SHA-256 与候选一致。双端 WAV SHA-256 均为 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`。独立对账日志 SHA-256 为 `346557c300d20df2f332467e77c54bc67f94ae1d5415be926b4be3e89397d5fe`。

已发布主验证证据索引 `evidence-sha256.json`（28 个文件，SHA-256 `1376749c523b6639db6c1394aa6eb288813bc6e712b08d8f12609f6edafc8e5f`）。CLI 坏档、高版本与旧工程的补充 Cook 尚在受管队列，本记录的 AMX-10 通过项为 Editor 探针。

## AMX-DESK-01 原生实测状态

| 原生用例 | 实测状态 | 本次对应自动结果 |
| --- | --- | --- |
| 实体声卡试听快照交叉淡化 | 未执行。需要实际声卡输出和听感判定 | AMX-05～07 已通过，留存生产 PCM |
| 桌面拖动停靠至 200 px 及多屏 DPI | 未执行。本批仅运行无头会话 | AMX-11 已执行 200 px 停靠布局、边缘命中和键序 |
| USB 耳机热插拔 | 未执行。需要实际接拔设备 | AMX-11 已执行模拟设备失效及过渡保留 |
| 蓝牙耳机断开／重连 | 未执行。需要实际连接和断开设备 | AMX-11 已执行模拟设备失效及单步推进 |

---

# task_93ca855e 音频混音共享 Release 验收

- 源码 `9cb4be552239d9ce863982fb248b12b7545ed941`，tree `fb8d37ebcb8c10b86d78e51c07f6727b94329c12`；`git merge-base --is-ancestor ca1fbf5 HEAD` 退出 0。工作区构建前干净。旧候选 14c7e3c 缺修复；3c8c9e6 含修复但与当前集成版公共源码不同。
- Windows x86_64 Release：`cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli` 退出 0；共享缓存，12m19s，既有未使用项警告。候选 `G:/work/github/MEgine/tmp/shared-release-candidates/9cb4be5/candidate.json`，SHA-256 `d5c30f2a2c3bb33e32ddbf5206218cacec2717685bc108bc9ea5679e4f2644be`。
- Editor `07bde180a6c2c6013ba762d4e4563779d62f60a49dcfc324c4c7fa15a4b8115e`；Player `fbf94ab7c502fee17cd413b97357ad9276af5ed3f31736ef3272cd81b92c9650`；CLI `0e9b11f20d986f804807b6d7abf1e7f724e928fdc2e5976b41ce2dce2f8507c3`。三文件位于候选目录，可供 task_a7e4fc46 复审。
- `me-editor.exe --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/task_93ca855e/9cb4be5/editor` 退出 0，AMX-01～11 全通过。报告 `tmp/docs-artifacts/task_93ca855e/9cb4be5/editor/audio-mixer-editor.json` SHA-256 `61da5f0e29a45fa2bddcbad819217cb2ed0ff721da894bd5e4d5affd7de5245e`。包含实际路由 PCM、进度 50%／单步 52%、三档按钮边缘及中心命中、完整正反焦点环。
- `crew-build -- <候选>/me-cli.exe build assets/audio-mixer-snapshots --target windows --out tmp/docs-artifacts/task_93ca855e/9cb4be5/pkg` 退出 0；包内 Player 哈希与候选一致。`<pkg>/me-player.exe --project <pkg> --scene assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron --frames 12 --headless-audio-capture tmp/docs-artifacts/task_93ca855e/9cb4be5/player.wav` 退出 0；`python scripts/verify-audio-mixer-snapshots.py --editor tmp/docs-artifacts/task_93ca855e/9cb4be5/editor --player tmp/docs-artifacts/task_93ca855e/9cb4be5/player.wav` 退出 0。
- MX-01～08 通过。MX-04 最大误差 3.68e-8；MX-05 最大相邻跳变 L 9.12249e-5、R 4.58658e-5；MX-06 双声道 RMS 比 0.312485／0.312527，缓存与欠载均 0；MX-07 9600 帧双端最大差 0、二次 Play 还原；MX-08 瞬切和仲裁通过。Player WAV SHA-256 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`。
- V1～V3 三档整窗图像沿用 `docs/test-records/subtask_45a7e626.md`：旧候选 3c8c9e6 的独立探针图在 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/visual/`；该图不是本次 9cb4be5 抓帧。当前候选以 AMX-11 数值回执复核；新候选的三档整窗图未重新采集。
- Player 输出 `SceneMetaMissing: scenes\MixerVerify.mscene.bin: expected a scene sidecar`，但退出 0 且 PCM 对账通过；提示来自 `crates/me-project/src/scene_list.rs:193`，包 manifest 的 startup_scene 指向烘焙场景，需排查包内 sidecar 告警，不将退出 0 当作告警不存在。
- AMX-DESK-01：物理声卡试听交叉淡化、原生拖拽停靠缩放、USB 热插拔、蓝牙热插拔均未执行；本任务禁止前台 GUI／键鼠注入，且物理音频外设不可由无头探针模拟为真实设备。离屏几何与设备失效模拟如上，不能替代这些原生实测。
- 资产包为临时产物，供本次复核；不提交原始图像、WAV、JSON 或包。初次 Editor 输出使用共享绝对路径时退出 1（output must be within tmp/docs-artifacts），改用工作树相对路径后通过。

## 制作人返工复核：同候选整窗前置缺失

- 复核时任务分支 HEAD `df0780dc996b7a6b7000aaa5d3207248aeb88dba`，本地 `origin/rewrite/v2` 为 `3ab8d0f9cf16927d1b8b322234a75e7ce20c273e`；`git merge-base --is-ancestor ca1fbf5 HEAD` 退出 0。共享候选 `b13f91f` 与当前集成源码不一致，不能作为当前版本冻结产物。
- 当前源码 `crates/me-editor/src/headless_audio_mixer.rs:28` 的 `--verify-audio-mixer` 只运行混音数值／PCM 验证，未合入 `subtask_45a7e626` 临时整窗探针；`crates/me-editor/src/main.rs:866` 的通用 `--capture-editor` 未提供混音夹具与停靠状态。缺少同候选三档 Mixer 和 200 px Inspector 整窗图，不能以 3c8c9e6 临时探针图冒充。应合入正式离屏 amx-capture，再冻结包含该提交的共享 Release，并同候选补跑 V1～V3 与 MX-04～08，交 task_a7e4fc46。
- 排队命令 `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli`：确认前置缺失后在受管队列等待阶段取消，未产出新候选，不能声称构建通过。复现定位：`rg -n 'capture-editor|verify-audio-mixer' crates/me-editor/src/main.rs crates/me-editor/src/headless_audio_mixer.rs`。
- 旧 `9cb4be5` 三端指纹、AMX-01～11 与 MX-01～08 结果见上文；`3c8c9e6` 临时探针图按原版本归档于 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/visual/`，不得当成 9cb4be5 或新候选图。
- 原显式 `--scene` 的 `SceneMetaMissing` 告警见上文。另复核 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/producer-668-default-startup/`：`exit-code.txt` 为 0，`player.log` 空，`verify.log` 记录 MX-01～08 通过、MX-07 9600 帧最大差 0；`player.wav` SHA-256 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`，与原 PCM 一致。
- AMX-DESK-01 声卡听感、原生停靠与 DPI、USB 和蓝牙设备热插拔继续逐项未执行，原因见上表；离屏数值结果不能替代物理设备实测。

## 75906d7 同候选正式复验（2026-12-06）

- 冻结主干 `75906d70798602fddd11dd977e4b9a9b01d44d44`，构建工作树 `e7a5cc1d1e5ad7f418fe32ece6283c4e294c71a2` 与该主干仅有两份测试记录差异；包含 `ca1fbf5` 与 `3a0417e`，两项 `git merge-base --is-ancestor` 均退出 0。`b13f91f` 不包含正式抓帧提交，不能复用。
- `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`：受管共享缓存，退出 0，编译 12m34s。日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/build-75906d7.log`。候选 `G:/work/github/MEgine/tmp/shared-release-candidates/75906d7/candidate.json` SHA-256 `9364c5efdb6a8df438cd085449c1bee57c568aa5a215b96b7faf2454148e052e`；Editor `3db485bc79da5f950bd6ac9fcd10aedb53a17dafb0017a1d1a9fa0a483d04bb2`；Player `085fe906c8d7ad93aa34b66d5480f8c87b1b7c0270260c52c3f99d0e2c13fbc8`；CLI `b0c54622195f3804b60a3e5144204e089a6b147ec44178493f72f54c7e49f4e3`。
- `<候选>/me-editor.exe --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/task_93ca855e/75906d7/editor --capture-audio-mixer-frames`：退出 0，AMX-01～11 全通过。报告及 8 张整窗帧持久副本 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/75906d7/editor/`；报告 SHA-256 `a80a3e9af001ebc7de0ba3e3e04bc3f127a4f1492a6ae9fd91a3f07cb027dc46`。首次将输出指定为工作树外绝对路径退出 1（output must be within tmp/docs-artifacts），改用上述相对路径通过。
- V1～V3：560／300／200 px Mixer，200 px Inspector 回退及拾取共 8 帧；包含 560／300 Out、设备失效及暂停进度。生产控件采样的中心与边缘命中、裁切焦点显露、完整正反 Tab 环均通过；560／300／200 档分别采样 60／45／42 个按钮，Inspector 9 个。实际路由试听 PCM、失效 50% 和单步 52% 通过。Inspector 帧存在前序夹具音频资源缺失提示，见 `inspector-200-picker.png`，该提示不应解释为路由资源完整。
- `crew-build -- <候选>/me-cli.exe build assets/audio-mixer-snapshots --target windows --out G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/75906d7/pkg`：退出 0；包内 Player SHA-256 与候选一致。`<pkg>/me-player.exe --project <pkg> --nographics --frames 12 --headless-audio-capture tmp/docs-artifacts/task_93ca855e/75906d7/player.wav`：退出 0，日志为空。`python scripts/verify-audio-mixer-snapshots.py --editor tmp/docs-artifacts/task_93ca855e/75906d7/editor --player tmp/docs-artifacts/task_93ca855e/75906d7/player.wav`：退出 0；日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_93ca855e/verify-75906d7.log`。
- MX-01～08 全通过：MX-04 最大误差 3.68e-8；MX-05 最大相邻跳变 L 9.12249e-5、R 4.58658e-5；MX-06 双声道 RMS 比 0.312485／0.312527，缓存与欠载 0；MX-07 同候选包内 Player 和 Editor 逐帧 9600 帧最大差 0，二次 Play 恢复；MX-08 瞬切与仲裁通过。WAV SHA-256 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`。旧版 9cb4be5 回执、原显式 scene 告警、默认启动复核与 3c8c9e6 图的版本归属保留上文。
- AMX-DESK-01：真实声卡交叉淡化听感、原生拖拽停靠及缩放／DPI、USB 热插拔、蓝牙热插拔分别未执行；本单禁止前台 GUI，物理声卡与外设未作自动化实测。无头几何与设备失效模拟不替代上述项目。
- 交 `task_a7e4fc46` 复用上述候选及报告；无头验收通过，原生实测逐项保留未执行状态。
