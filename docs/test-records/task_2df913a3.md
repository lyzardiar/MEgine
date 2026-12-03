# task_2df913a3 音频混音夹具与独立对账

依据 `docs/designs/audio-mixer-snapshots.md` §1.2、§4.1～4.3。源码基线为 `cd2b297`。

## 变更

- `assets/audio-mixer-snapshots/clips/` 提供两段原创正交直流 WAV、一段原创三频 Vorbis OGG，以及对应的 v2 导入侧车。OGG 用 200、300、500 Hz 的正弦／余弦合成，首尾各做约 0.1 秒线性淡变，以 FFmpeg/libvorbis Q7 编码并固定 Ogg 流序列号。
- `assets/audio-mixer-snapshots/ProjectSettings/AudioMixer.ron` 固化五组三级路由与三套快照。自定义 ID 采用 §4.1 列出的固定 UUID。
- `assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron` 及侧车、`meproject.ron` 提供独立项目入口。默认只起播 Weapons 和 Music 的校准 WAV。Sfx 叠加、旧默认路由、缺失引用和独立流式音源由探针按用例触发。场景使用此分支的文本 schema 51。
- `scripts/verify-audio-mixer-snapshots.py` 直接读取 Editor 与 Player 的主总线 PCM。校验 RIFF 格式、帧数、有限值、逐样本误差、MX-05 跳变、MX-06 两声道 RMS 与比值、计数、MX-07 双端差异及二次 Play 恢复。MX-03 去重告警和 MX-07 文件状态由生产探针写入回执。
- `scripts/test-verify-audio-mixer-snapshots.py` 使用独立合成输入回归校验器。

## 验证记录

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `npm.cmd run check:asset-meta` | 暂存门禁通过，缺失、未跟踪、错误均为 0 | 0 |
| `git ls-files -- assets/audio-mixer-snapshots` 与暂存 blob 核对 | npm 门禁扫描范围之外的 3 个音频和 1 个场景均已配对侧车，暂存内容与本地校验输入一致 | 0 |
| `python tmp/docs-artifacts/task_2df913a3/check-fixtures.py` | 两段 WAV 均为 48 kHz 双声道 Float32、4,800 帧、38,444 字节，样本位模式精确；OGG 页尾粒度与离线解码均为 288,000 帧；GUID、路由、快照与场景引用一致 | 0 |
| `python scripts/test-verify-audio-mixer-snapshots.py -v` | 11 项通过，覆盖合格输入、错帧数、晚一帧、左右互换、单声道头、非有限值、样本超差、双端超差、RMS 比值超差、非零计数和二次 Play 未恢复 | 0 |
| `git diff --cached --check` | 通过 | 0 |

对解码源离线应用参考增益，左声道 W1/W2 RMS 为 0.2015020／0.0629664，右声道为 0.2014617／0.0629622。W2/W1 分别为 0.3124853 和 0.3125266。原始日志、夹具 SHA-256 和生成记录位于 `tmp/docs-artifacts/task_2df913a3/`。

## 候选验证交接

当前基线缺少 `--verify-audio-mixer` 和 `--headless-audio-capture` 入口。补充的 `crew-build -- <共享 target>/release/me-cli.exe cook <夹具副本>` 在受管队列中取消，Cook 未执行，无 Cook 退出码。资源 Cook、生产双端采样、场景中的实际混音路由、真实流计数以及停播后的文件释放均待 `task_0350331b` 在集成 Release 候选上验证。

```powershell
python scripts/verify-audio-mixer-snapshots.py --editor "$RunDir/editor" --player "$RunDir/player_mx07.wav"
```

通过 `--help` 查看逐用例帧数、采样文件名和 `receipt.json` 字段。规格只定义 Editor 输出目录，本任务约定目录中的文件名、完整帧数和回执形状，供生产捕获探针对接。MX-02 保留恢复 Sfx 后的一个 tick，MX-04 保留到达终点后的一个 tick。
