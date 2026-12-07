# subtask_e0284540 Android S1-B 后台驻留

- 候选 `ba47efd9950393fcdb83a636749be2db49aec15b`；冻结 CLI SHA-256 `22e5160138defd334f6641fa8f6b7d84a582c68d17dd72b619461e1fff6e36e5`；冻结 APK SHA-256 `9ac69704347e8f87cd569ea704a8b6a51777845dc9ad4ec91b84ef9001fa950f`，均复算一致。冻结候选 `G:/work/github/MEgine/tmp/docs-artifacts/task_e42e9571/candidate.json`。
- 目标：§3.2 Android 挂起／恢复，S1-B 原夹具 `tmp/docs-artifacts/task_e42e9571/runtime-android`，API 36 x86_64，AVD `MEgine_AnimQA_79a0539`，端口 5658，`-no-window -no-audio -no-snapshot -read-only -gpu host`。
- 冻结 APK 没有池条目观测日志；在独立候选源码副本 `tmp/docs-artifacts/subtask_e0284540/source` 仅增加只读探针：`crates/me-render/src/render_texture/pool.rs` 暴露条目的槽号、尺寸、targets 是否存在和池记账字节；`crates/me-android-player/src/presentation.rs` 转发；`crates/me-android-player/src/runner.rs` 在释放前、释放后和恢复首帧提交后写 logcat。未修改业务源码或冻结产物。构建后仅把探针副本三个文件换行符还原为原文件 LF，不改变编译语义。
- 使用冻结 CLI 和 `build-platform.ps1` 同一工具链，`crew-build -- powershell -NoProfile -File G:/work/github/MEgine/tmp/docs-artifacts/subtask_e0284540/build-probe.ps1`，退出码 0；仅构建 x86_64 探针包。探针 APK `tmp/docs-artifacts/subtask_e0284540/apk/camera-render-texture-fixtures-debug.apk`，SHA-256 `0981878ecc446a1d76fcf2cee0654ba238c7f1a9fe77060019f4d9070f06a759`。
- 运行 `python G:/work/github/MEgine/tmp/docs-artifacts/subtask_e0284540/run-probe.py`，最终退出码 0。安装、启动、HOME 切后台、重新启动、三次 pidof、logcat 和模拟器关闭均退出 0；引导探测前两次退出 1，随后启动完成。首次运行因 Windows GBK 解码日志失败退出 1，修正 UTF-8 容错后重跑；保留 `run-first.log`、`commands-first.json`。

| 状态 | PID / 帧 | RT 槽位 | 有效尺寸 | targets 存在 | 池记账驻留字节 |
|---|---|---:|---|---|---:|
| 挂起前 | 2128 / 1753 | 5 | 512×256 | 是 | 1,048,576 B |
| 后台释放后 | 2128 / 1753 | 5 | 512×256 | 否 | 0 B |
| 恢复首帧提交后 | 2128 / 1754 | 5 | 512×256 | 是 | 1,048,576 B |

池记账后台 0 B、保槽及保尺寸均通过；本值读取运行期池条目并按其尺寸及双颜色纹理公式计算，非驱动实测物理显存。探针无法证明 GPU 驱动已实际回收内存，故物理显存降为 0 B 未实测，不能将该项或 §3.2 全部判通过；恢复首帧画面像素亦未在本次采集，已有上游验收另行记录。没有据此推断缺陷。

原始证据（本机，不提交）：`tmp/docs-artifacts/subtask_e0284540/{build.log,build.exit,run.log,run.exit,commands.json,logcat.txt,markers.txt,emulator.log}`；logcat SHA-256 `9d492f7dc61f915ac4c2bc41ba5c878fc7a7adca0e4edc8bcb314ca8fe6a545c`，markers SHA-256 `80544bda52f75b0286631f72056c79a9cba87066972bcb0d4b61bc5771891c7c`。构建和运行脚本分别在同目录 `build-probe.ps1`、`run-probe.py`。
