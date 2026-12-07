# task_fcd1777a · Mixer 混响 Release 验收

规格见 [音频混音分组单级混响 §§4–5](../designs/audio-mixer-group-reverb.md)。本单变更仅为本验收分片。下列 `tmp/` 路径相对主工作区 `G:/work/github/MEgine/`。

## 候选与复现

- `origin/rewrite/v2` 开测时为 `c5b58930db5549bf10929feeb881c69ba83fe959`。`2658920de3b5647c293e7beef41cc3e1601a8ad4` 的候选构建树 `f8e55cebb259ee043797873a5449b9ce57d44c36` 与主干只差三份验收分片。制作人指定共用 `e3eab38` 完成本单矩阵与视觉帧，另用 `2658920` 确认发现的 Editor 缺陷。无 Release 重编。混响作者修复 `61fc7d2` 已核为 `e3eab38` 祖先。两个版本之间混响规格、基础夹具、`me-audio`、`me-project`、`me-cli` 及 Cargo 锁文件／根配置一致。
- 固定候选 `e3eab3896336ebeae10256a1c6da6425d966b8b0`，Release `x86_64-pc-windows-msvc`，默认 features、locked、offline。目录 `tmp/shared-release-candidates/e3eab38/`，清单 SHA-256 `1c8af5692051e5bc09426b82fa8a2cfc6ac31c6b6b68c05220277d569af5cfad`。锁文件 SHA-256 `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`，根 Cargo.toml SHA-256 `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3`。

| 冻结产物 | SHA-256 | 字节 |
| --- | --- | ---: |
| `me-editor.exe` | `0df908a420ba2e7a42ac1ea9d4ca5697ef82ee0445f7e3fc55a05166ed766e54` | 117217792 |
| `me-player.exe` | `b4d59b7b23554c1b53c62b58fbb5132b58a8320b759728ac31fa38162cf34f78` | 71771136 |
| `me-cli.exe` | `21b65d6faf45bc46bc4a4d5112b02c0fcac51910bc1718e963d2c8ff0c080ecc` | 52912128 |

从仓库根执行。Editor 的证据目录须位于当前 checkout 的 `tmp/docs-artifacts/` 下。用新的输出子目录复跑，真实进程参数和工作目录见每项的 `*.command.json`。

```powershell
$root = 'G:/work/github/MEgine'
$candidate = "$root/tmp/shared-release-candidates/e3eab38"
$proof = 'tmp/docs-artifacts/task_fcd1777a'
& "$candidate/me-editor.exe" --nographics --verify-audio-mixer "$proof/author-replay" --capture-audio-mixer-frames
$env:MEGINE_REVERB_MANAGED = '1'
crew-build -- python -B "$proof/verify-reverb.py" matrix-replay
```

脚本用冻结 CLI 执行 `build <fixture> --target windows --out <package>`。Editor 用 `--nographics --verify-audio-mixer <dir> --project <fixture> --frames <steps> --audio-capture-actions <plan>`。Player 从包内运行 `--project <package> --headless-audio-capture <wav> --frames <steps> --audio-capture-actions <plan> --audio-capture-report <report>`。夹具在 `tmp/docs-artifacts/task_fcd1777a/inputs/`，Cook 包在 `tmp/shared-release-candidates/e3eab38/reverb-task_fcd1777a/`。独立 Python 逐帧判定使用闭式抽头与各次反馈相乘的参考值，门控、推子和时刻由规格直接给出。干声和期望正零检测位模式。每步 800 帧，输出 48 kHz 双声道交错 IEEE Float32。

## 已复现缺陷

- **P1 · RV-06 两种场景切换策略均泄漏旧混响**。在第 800 帧切到 `Quiet`，第 3200 帧将含脉冲的场景切为 `scenes/Silent.mscene.ron`。两次切换均已确认换场，Editor 进程退出 `0`。第 3578 帧左声道为 `0.01867347024`，应为 `+0`。两种策略整段最大误差均为 `0.01867347024`。候选 `2658920` 独立复现同值。
- **P1 · RV-06 ResetToStartupSnapshot 保留了旧快照**。同一复现中，切换回执仍为 `Quiet`，应为 `Default`。KeepCurrentSnapshot 的快照值 `Quiet` 符合规格，但同样泄漏尾音。代码核对位置为 `crates/me-editor/src/play_scene_switch.rs:147`，该换场回调缺少 Mixer 场景复位调用。参照 Player `crates/me-player/src/scene_switch.rs:87` 与 `crates/me-audio/src/mixer_session.rs:60`。复现命令如下，切换方案由将两处 `reset` 换成 `keep` 选择。

```powershell
& "$candidate/me-editor.exe" --nographics --verify-audio-mixer "$proof/replay-scene-reset" --project "$proof/inputs/scene-reset" --frames 10 --audio-capture-actions "$proof/latest-trunk-repro/rv06-scene-reset/editor/plan.json"
```

`2658920` 定向复现使用同一命令并替换候选目录。其 Editor SHA-256 为 `891332d0d8954e44a636290154206fc858d2b41c9e24749063d6f7f0117baec7`，报告 `tmp/docs-artifacts/task_fcd1777a/latest-trunk-repro/report.json` 的 SHA-256 为 `e12c1cc876e7a0df6ca11d32dc01d5c2b85fda0a892025224903a574beed12af`。

## RV-07 Editor 作者与视觉

Editor 作者入口退出 `0`，12 项通过。覆盖添加、旁路、数值校验、撤销／重做、保存重开、移除撤销、分组／快照切换及 Play 临时改动和 Stop 恢复。保存重开值为 Sfx `178d5335-087e-5da5-a61f-587c81a45185`（旁路、Wet 0.75、Decay 2.4 s）及 Weapons `2bb7b695-b097-5d58-8562-07217bcb925a`（启用、Wet 0.25、Decay 1.2 s）。AMX-04 的旧路由／孤儿重新绑定通过，记录一次孤儿告警，基准最大误差 0。

共享原件位于 `tmp/docs-artifacts/task_fcd1777a/author/`。提交给 `task_0d5ceadf` 的 14 张原始状态帧在 `author/rv-07-frames/`，包括 560／300／200 px 布局和 Play、Stop、只读、非法输入、重开状态。指纹清单 `author-visual-inventory.json` 的 SHA-256 为 `2eab9189aa834c3bfd0b21d42d64f5856b67025f155a461864173ea1fbd4504f`。保存的 `author/rv-07.saved.AudioMixer.ron` 的 SHA-256 为 `6fdbb3bbdf156995d0aafda1ec8d325f65e52d219a82c9e9cf2b92d45071cd90`。

## 独立 PCM 与 Cook 结果

**本轮验收不通过，差异限于上列 Editor RV-06 两个子用例。** Editor 采集 30 项均退出 `0`，逐样本 28 通过、2 失败，共 284,000 帧。Cooked Player 采集 27 项均退出 `0` 且逐样本通过，共 260,000 帧。26 组双端配对的 253,600 帧 WAV SHA-256 全部一致。通过项对独立参考的最大每声道绝对误差为 `1.9868214962e-8`，阈值 `1e-6`。干声校准脉冲在两端均为绝对帧 0。各子项的动作绝对帧、样本数、检查点实测及 WAV／回执指纹见最终报告。

| 规格 | Editor／Cooked Player 通过数 | 实测摘要 |
| --- | --- | --- |
| RV-01 | 7/7、7/7 | 无文件、v1、v2 空槽／稳定旁路／wet=0、孤儿及旧 bus 等七组，每组每端 6,400 帧。逐位与独立干声和无文件基准一致，磁盘状态不变。 |
| RV-02 | 3/3、3/3 | 独立固定脉冲各 26,400 帧，首四抽头均为 0.125，第 2846 帧为 0.08299176395。插入顺序首抽头 0.015625。wet=0.25 的干声 0.375、首抽头 0.03125。 |
| RV-03 | 2/2、2/2 | 共用 RV-02 固定脉冲采集的尾段，加一条 25,600 帧定向回放。第 3200 帧 Stop 后与持续零输入基准一致。三处测点为 0.0002684013452／0.0001782008039／0.0001183135901，对应 −53.3625065／−56.9200071／−60.4775076 dB。 |
| RV-04 | 3/3、3/3 | 每组每端 6,400 帧。B 右声道逐位 −0.25。第 3200 帧 Solo B、第 4800 帧取消 Solo 的时序覆盖子组及祖先延迟线清空。 |
| RV-05 | 5/5、5/5 | 每组每端 6,400 帧。A／Sfx 即时门控、1600 帧增益／静音快照及恢复通过。动作落在第 3200／4800 帧，恢复后的第 5367 帧在参考容差内。 |
| RV-06 | 8/10、7/7 | 双端启用／Wet 240 帧端点、Decay 中途／端点／打断及旁路清空通过。Decay 动作帧为 1183、1263、1301／1479／3500／3500。Editor Pause／Step／Resume 为 3200／3200／4000，实际推进 800 帧，Stop 重进后 4,800 帧正零。Player 重启的 6,400 帧正零。Editor 两种换场策略失败见上。 |
| RV-07 | 1/1、1/1 | 保存后的项目配置进入 Cook 包，双端 6,400 帧匹配独立真值。作者操作和离屏帧见上。 |

Cook 合法包 15 个均退出 `0`。逐包比对包根 Mixer 文件 SHA-256、manifest 的 BLAKE3 和冻结 Player SHA-256。无 Mixer 的包没有文件，manifest 按格式省略相应字段。作者保存包的 Mixer SHA-256 与源 RON 同为 `6fdbb3bbdf156995d0aafda1ec8d325f65e52d219a82c9e9cf2b92d45071cd90`，BLAKE3 为 `b3849f37e0e2f8a0412c6ee4f866029ff07142ba9ef3e6245b1517c0a7e2b554`。拒绝包覆盖 Wet 1.5、Decay 0.1 s、schema 999，三条命令实际退出 `3`，均未发布目标目录。

原始矩阵为 `tmp/docs-artifacts/task_fcd1777a/matrix/matrix-report.json`。初版判定误报无文件包缺少哈希，修正可选字段解析后，执行 `python -B tmp/docs-artifacts/task_fcd1777a/verify-reverb.py --recheck matrix`，复用原 Cook 与 WAV，退出 `1`，仅剩两条 Editor 换场失败。最终报告 `tmp/docs-artifacts/task_fcd1777a/matrix/matrix-verified.json` 的 SHA-256 为 `6739fe6747b7645925c046a6c98c58171ceac135a385a67beb6ea718dee0f29c`。实际命令、退出码和原件同目录留存。修复后重测 Editor 两种换场及 Stop 重进即可确认会话清理。
