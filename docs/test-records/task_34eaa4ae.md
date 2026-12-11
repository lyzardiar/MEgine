# task_34eaa4ae · Mixer 低通 Release 验收

依据 [低通主规格 §4～5](../designs/audio-mixer-group-low-pass-round3.md) 和 [低通 UE §4](../designs/audio-mixer-group-low-pass-ue.md)，同一 Windows x64 Release 候选上，LP-01～06 Editor 26/26、隔离 Cooked Player 26/26，LP-07 作者事务通过，LP-08 Cook 通过。另有 7 条路由和重启补验通过。功能验证无失败项。已交付 22 张离屏帧、交互回执和帧清单，供 task_9a16a340 完成独立视觉签收。

## 候选

- 开测与复核时，远端 refs/heads/rewrite/v2 均为 c3a8a1b5778f799cfa8e289461358f918bc56848。源码树为 4a6c144eb534bd7b4a960d6e7b74ff9f3a78ae5e，与实现提交 15317e955f50d8cca9b452737cee559019ffce47 的完整树一致。逐份核对共享候选清单，无匹配产物。旧混响候选 c2d6a7e 与本次源码及 Cargo.lock 不匹配。
- 用受管 Cargo 和继承的主工作区 target/ 构建一次。Release，x86_64-pc-windows-msvc，默认 features，locked，Cargo / rustc 1.100.1。退出 0，用时 13 分 52 秒。冻结目录 tmp/shared-release-candidates/c3a8a1b/，路径相对 G:/work/github/MEgine/。冻结清单 SHA-256 为 0887d1c07c12d24232dc448eb6ee72c6052c7185b0ddc4ad5a5f4f71fa66705a。
- Cargo.lock SHA-256 为 b065295885fb2c3b00681d8efdd04f0524c17174a3465f3c92655e441f1e7f4f。Cargo.toml SHA-256 为 54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3。

| 冻结文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| me-editor.exe | 122804224 | c9b5b9b50385339d677507963fd64475b25f21f79b97b3d32bc1f2e8190cd8b9 |
| me-player.exe | 75254784 | 5075fafd46e16b0510eeb7592eafb2efe2f5795cab395a4d7740b8b0ab6c69e9 |
| me-cli.exe | 54379520 | b652933922facb710c71128220732ccebed0c6abb5f59b113f232d8eac9cd6db |

## 双端 PCM

每端先单独从生产主输出采集直通校准。常规源起点为 0，LP-06 单步为 550。48 kHz 双声道 Float32，每固定步 800 帧。按原始事件表生成计划，独立脚本检查真实命令回执、帧数、校准起点、逐位区间及误差。Editor 130,560 帧，Player 127,360 帧，共 515,840 个样本。以下帧数为规格断言窗口。

| 用例 | Editor / Player 通过数 | Editor / Player 帧数 | 最大逐样本绝对误差 | 实测 |
| --- | --- | --- | ---: | --- |
| LP-01 | 9 / 9 | 40,960 / 40,960 | 4.4323827e-9 | 六种直通逐位一致。旧版混响达到 1e-6 门限，兄弟组和左右声道隔离通过。六条补验在绝对帧 800 和 1600 切换 Sfx 静音，缺失与隐式 v1 走 Sfx，显式 v1 孤儿走 Master。打开和 Play/Stop 后源配置保真。旧版 Inspector 与 Mixer 实际试听由 AMX-05 覆盖，作者和场景脏标均为 false。 |
| LP-02 | 3 / 3 | 14,400 / 14,400 | 2.2428141e-8 | 两端 200 / 1000 / 10000 Hz 分别为 −0.17056 / −3.01030 / −19.42681 dB。右声道逐位正零。 |
| LP-03 | 1 / 1 | 3,200 / 3,200 | 2.3752898e-8 | 动作帧 1001、1121、1501、1621、1901、2183、2501。361 帧稳定旁路区间双声道逐位一致。 |
| LP-04 | 4 / 4 | 25,600 / 25,600 | 2.3479888e-8 | 快照和截止在帧 3200 各自生效。A 或 Sfx 在 3200 静音、4800 解静音，静音逐位正零，恢复保留滤波历史。 |
| LP-05 | 4 / 4 | 12,800 / 12,800 | 3.3643478e-9 | 共存、混响位于当前组或父组、帧 801 两条命令同帧生效。 |
| LP-06 | 5 / 5 | 33,600 / 30,400 | 2.3752898e-8 | Solo 帧 3200、3201、4800。Editor 单步绝对帧 1600～2399，推进 800 帧，实测动作帧 1551、1600、1600、1671、2051、2171、2400、2451、2733、3051。两端帧 3200 换场后各 4,800 帧逐位正零，Keep 保留 neutral-marker，Reset 使用 Default。Editor 在 3200 实际 Stop→Play。Player 帧 3199 脉冲可测，同一包从新进程启动 silent.mscene.bin 后 4,800 帧逐位正零。 |

## LP-07 与 LP-08

- LP-07 使用真实 Mixer 控件与作者事务。验证默认 5000 Hz、1234.5 Hz 编辑、旁路读数、撤销重做、移除撤销、组改名换父、切换快照、Master 禁用、写保护与 Play/Stop 恢复。显式保存 v3，再经 MixerReload 重开。A 保存 1234.5 Hz 旁路及混响，B 保存启用的 5000 Hz，稳定 ID、路由及独立脏标通过。作者探针整体退出 0，13 通过、0 失败。560 / 300 / 200 px 面板的低通与混响顺序、Tab 顺序及 200 px 双向滚动回执均已生成。
- LP-08 合法显式 v1、带混响 v2、LP-07 已保存 v3 的源和包根 ProjectSettings/AudioMixer.ron 逐字节相同。源缺失时包内同样缺失。隐藏 v3 源工程后，从隔离包根启动包内 Player，实测 B 的 5000 Hz 脉冲响应，最大误差 4.5141185e-9。包内 Player 与冻结产物 SHA-256 相同。
- 14 种非法配置分别对已有包和新路径验证，共 28 次预检退出 3。覆盖隐式 v1、显式 v1 和 v2 带 Some 或 None 低通字段、Master 低通、19.9、20000.1、NaN、正负无穷、未来版本和损坏 RON。已有包全文件 SHA-256 清单一致，新路径均未创建。

| 合法包根文件 | SHA-256 |
| --- | --- |
| 显式 v1 | e7895e078c74191bbfad45e883ffb10fe0b85a80175df58d789589c8eac67cee |
| 带混响 v2 | 69b0ae5431e1abf7772d82b3787ac4ab10d0cd2285e350c8cc7525d7e4ff2e57 |
| LP-07 已保存 v3 | bafa7f0d74ff144006775ae574e4cac7e6eae4aa9e9ccd55f0dadcb508043e09 |

## 命令与产物

首次冻结命令如下。现有候选可直接用于复跑。

~~~powershell
cargo build --release --locked --target x86_64-pc-windows-msvc -p me-editor -p me-player -p me-cli --message-format=short
~~~

在托管 checkout 根复跑。将归档的脚本复制到独立证据目录，并指定独立的包目录，保留本单正式证据。

~~~powershell
$proof = 'tmp/docs-artifacts/task_34eaa4ae-replay'
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/c3a8a1b'
New-Item -ItemType Directory -Path $proof
Copy-Item 'G:/work/github/MEgine/tmp/docs-artifacts/task_34eaa4ae/run-release.py' $proof
$env:MEGINE_LP_EVIDENCE_ROOT = $proof
$env:MEGINE_LP_PACKAGE_ROOT = 'lp-task_34eaa4ae-replay'
python -B scripts/verify-audio-mixer-low-pass.py generate --out "$proof/fixtures"
crew-build -- python -B scripts/verify-audio-mixer-low-pass.py self-test --fixtures "$proof/fixtures" --out "$proof/synthetic"
crew-build -- python -B "$proof/run-release.py" batch
crew-build -- python -B "$proof/run-release.py" supplemental
& "$candidate/me-editor.exe" --nographics --verify-audio-mixer "$proof/author-replay" --capture-audio-mixer-frames
~~~

以上构建仅在初次冻结时执行过一次。batch 和 supplemental 各退出 0。矩阵中每项的 *.command.json 保留实际命令、工作目录和退出码。Editor 使用 --nographics --verify-audio-mixer 与 --audio-capture-actions。CLI 使用 build <source> --target windows --out <package>。Player 从包目录使用 --nographics --headless-audio-capture、--audio-capture-actions 和 --audio-capture-report。逐项动作的计划帧和实测帧见 pcm/<用例>/<端>/report.json。

首轮夹具给定的 Ui ID 和音频挂载路径有误。修正后续跑遇到旧输出目录与旧校准回执。归档两轮日志，换用空输出目录复跑并重做干声校准。成功复跑沿用同一冻结版本。真值生成和 28 个合成正例、8 个故障注入自测均退出 0。缺样、错帧、超差三种损坏输入独立经 verify 实测均退出 1，详见 oracle-rejections.json。

原始证据已归档到主工作区 tmp/docs-artifacts/task_34eaa4ae/。隔离发布包位于 tmp/shared-release-candidates/c3a8a1b/lp-task_34eaa4ae/。仓库交付仅含本记录。

| 文件 | SHA-256 |
| --- | --- |
| scripts/verify-audio-mixer-low-pass.py | 80d27fa2ad959b92ed65a6c50823256b19964c40897e4145d428cf399ae697f1 |
| fixtures/manifest.json | 62319616ff3bf456d8cb4a66d24d62ba71677a681184fea71ce9c671302096fc |
| fixtures/events.json | 9c7f5c71e00f2524018bfd2826bc453128b3e7a58bf3a1a5c1127fdc134a663a |
| run-release.py 实测版 | daa4e563be224a9ca6f91a294047ef03aa044ca1249b63f63cc8c3dc0caf9b27 |
| run-release.py 归档版，增加复跑目录参数 | 811466a7c51a83bcc19cac8a4dc907d0a2e90c0b190ea0347dc8cc3a1935610f |
| matrix.json | 2c2c8b9c119b0806dc854eccf24e8bd1ff0509b3509f1af5d8ccf822039c545a |
| author/audio-mixer-editor.json | 92c959090b765e2bb6179f3f8249ed585aae05424b853e562648390f25fcac55 |
| author/lp-07-frame-hashes.json | 9d30e723207fc249e2830a7562561f25bf652586db7839e0e1db50d320cdb7e2 |
| cook/lp08.json | 9541495d29dd0a2ea1dd3ce45aa6c277579cf136fd675ad53acd803e467bc7a5 |
| supplemental/summary.json | 8b0dfffe9994547d616fdba8ae4f1706a10b0106885cc2b110815a90d5214b20 |

视觉走查采用 author/lp-07-frames/ 中的原始帧和 author/audio-mixer-editor.json 中 LP-07 的 ui_states、layouts、play 回执。重点帧为 mixer-200-both-inserts-error.png、mixer-200-tab-forward.png、mixer-200-tab-reverse.png、mixer-300.png、mixer-560.png、saved-reopened.png 和 stopped.png。视觉签收由 task_9a16a340 单独登记。
