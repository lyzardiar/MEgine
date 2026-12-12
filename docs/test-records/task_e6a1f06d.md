# task_e6a1f06d Mixer 回声作者入口走查

## 结论

冻结 Release Editor 的 ECHO-U01～06 探针全部通过。Mixer 共 20 项通过、0 项失败，进程退出 `0`。本次核对了生产面板输入、作者事务、Play 隔离、档案字节和窄栏布局，并抽查两张 200 px 离屏帧。

集成候选显式保存 Mixer 为 **v5**。回声 UE 的 `ECHO-U04` 写的是回声独立交付时的 v4。此处按已签收的共享 Release 和[压缩器 UE §3、§5](../designs/audio-mixer-compressor-ue.md)核对 v5 写入、回声字段及重开值。共享 QA 另已覆盖 v4 回声档读入并保存为 v5。

## 版本与复现

- 候选 `d7b2d4758fc3a67354c20ec9c2b52da3983cac39`，二进制构建提交 `a0a08175d86ca7e019d2fad0c39ed79c87151038`，Windows x64 MSVC Release 默认特性。
- `tmp/shared-release-candidates/d7b2d47/candidate.json` SHA-256 `c067bde3297822d26e6ca2f32818cd34e53ad074b441e7741547e74fb4c77ddf`；`me-editor.exe` SHA-256 `bc68b728d7421c9b7ef38a56a49218211f3380d23d83b357d162a0f367b82df7`。两者均与[共享 QA 记录](task_f1ad6e6e.md)一致。
- 从任务工作树执行 `git diff --quiet d7b2d47 HEAD -- Cargo.toml Cargo.lock .cargo crates third_party scripts`，退出 `0`。从共享仓库 `G:/work/github/MEgine` 执行下列命令，产物路径相对该目录。

```powershell
& ./tmp/shared-release-candidates/d7b2d47/me-editor.exe --nographics --verify-audio-mixer tmp/docs-artifacts/task_e6a1f06d/d7b2d47/mixer --capture-audio-mixer-frames
```

首轮从任务工作树传入共享仓库的绝对输出路径，被产物目录检查拒绝，退出 `1`，诊断为 `output must be within tmp/docs-artifacts`。复跑从共享仓库传入相对路径，退出 `0`。两次日志和退出码分别见产物根目录下 `editor.log`、`editor.exit` 和 `editor-replay.log`、`editor-replay.exit`。

## 逐例核对

| 用例 | 实测结果 |
| --- | --- |
| ECHO-U01 插入与归属 | 通过。A 添加后显示 `Enabled` 和 `250 ms / 35% / 25%`，焦点落在 `Bypass`。顺序为低通、混响、回声。B 为空槽，Master 仅显示不可用说明。改名、换父、切换快照后 Echo 随原组。Project Settings 中切换旁路后，Mixer 标签页同步显示。 |
| ECHO-U02 参数反馈 | 通过。三字段均验证上下边界与 18 次非法提交。错误保留草稿和焦点，有效值、脏标、历史保持。Esc、换组和 Tab 清理错误。文本回显 `123.5 ms / 62.5% / 37.5%`，工程值 `123.5 / 0.625 / 0.375`。Feedback 向右键增加 1 个百分点，Delay 滑杆端点与拖拽同 U03。 |
| ECHO-U03 旁路与历史 | 通过。旁路后可编辑 Feedback；移除后焦点回添加，撤销恢复旁路和参数。五笔事务按顺序撤销和重做。Delay 拖拽实测 `1 / 2000 / 1001 ms`，松手合并一笔，Esc、换组和无净变化拖拽保持历史。撤销回保存基线清除脏标，低通和混响保持。 |
| ECHO-U04 保存重开 | 通过。v3 打开、试听和 Play／Stop 保持原字节，添加后出现 `Mixer *` 与 `Unsaved changes`。显式保存 v5，重开恢复 `Saved`、`Bypassed` 与三项小数值。外部改写阻断保存并保留 `Unsaved changes`，外部字节与超版本档案字节均保留。 |
| ECHO-U05 Play 临时编辑 | 通过。临时改为 `444.5 ms / 55.5% / 77.5%` 并旁路，切换快照后保持。Play 禁用结构操作、撤销、重做及保存。Stop 恢复作者配置、脏标和历史深度 `[2, 1]`，`Ctrl+Y` 可继续重做。写保护下 Play 临时改动被阻断。 |
| ECHO-U06 窄栏与键盘 | 自动断言通过。实际裁剪宽度 `560 / 300 / 200 px`，Echo 内容宽 `326 / 284 / 184 px`。200 px 下验证长组名、错误换行、只读原因的控件树布局和禁用状态。16 个 Tab／Shift+Tab 步骤验证滚动与命中，覆盖 `Remove Echo`、`+ Group`、`Clear Solo`。键盘可添加、旁路和移除，添加后聚焦 `Bypass`，移除后聚焦 `+ Add Echo`。错误帧显示 `0.9`、`ms` 与完整错误文案。只读帧显示面板顶部的磁盘变更原因，Echo 卡片在视口下方。 |

## 证据与覆盖边界

产物根目录 `tmp/docs-artifacts/task_e6a1f06d/d7b2d47/`。以下路径相对产物根目录。

| 产物 | SHA-256 |
| --- | --- |
| `mixer/audio-mixer-editor.json` | `df94d6aec33c74db9f5ec0b7b136ad78bd1b45f4df7056b17b98addfba71b88f` |
| `mixer/echo-u04.saved.AudioMixer.ron` | `d51dfc74bcffeb3120b98e7eed5064f8d05e7f22812c4c2c8614ae97e39617f3` |
| `mixer/echo-u06-frames/mixer-200-invalid.png` | `1d60f527d448ed0d06bc1a6087448ee3d204121fecd5ae69324bd2d24fbad155` |
| `mixer/echo-u06-frames/mixer-200-read-only.png` | `1b2a2c416246c01e8f7159f7044eca67afe54002eff5667eb475751a6e8da328` |

`mixer/echo-u06-frames/` 共七帧，含三档基准和 200 px 正反向焦点滚动。像素抽查覆盖非法输入和只读帧。只读 Echo 卡片的像素复验需由离屏探针在锁定后滚动到 Echo 再抓帧。参数探针直接覆盖 Delay 的指针滑杆和 Feedback 的方向键步长，其余滑杆与方向键组合未逐一回放。双端 PCM、Cooked Player 和发布沿用共享 QA 记录，本次走查未重跑这些批次项。
