# Editor 低帧率 · MIYU 取证续单

2026-12-06。任务分支 `agentcrew/task_dfd91849`。本单仅登记验证证据，业务源码、冻结候选及 MIYU 原现场均未修改。

## 候选与测试环境

- 工程工作区当前跟踪的远端 `rewrite/v2` 指向 `6daeacc9284a036453f3f9570a1373d11d860809`。查询 `git ls-remote origin refs/heads/rewrite/v2` 退出 0。远端默认 `main` 为独立初始提交 `35136de2abb3e12b8db41807f030dd4621dd4684`，`git merge-base HEAD origin/main` 退出 1。
- 冻结候选 `ef80ade4783c7f752196ebc5abb35b54abf4817b` 与 `rewrite/v2` 的树差异只有新增 `docs/test-records/task_8991cd35.md`，`Cargo.lock`、`Cargo.toml`、源代码和资产内容一致。配置为 Windows `x86_64-pc-windows-msvc` Release、默认 features、locked、offline。直接复用候选，未触发构建。
- `tmp/shared-release-candidates/ef80ade/candidate.json` SHA-256 为 `8b08818a56539d7e7342f5fc0ed6a074de70f64b70d471a739b25607d56a7c24`。同目录 `me-editor.exe` 实测 SHA-256 为 `130c6e2453f9863bbe502b97c26cb9f1195f8149f224b54bbdb1da269cecefae`，匹配清单。锁文件 SHA-256 为 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。
- 故障 EXE 路径为 MIYU 上的 `G:/work/git/MEgine_new/target/release/me-editor.exe`，历史实测 SHA-256 为 `1a7b4847a74898a3ea199b5eac17e907d8e820cca32cfa9a75dc016de20c3a50`。现有证据没有将该 EXE 绑定到可核验的源码提交、锁文件或构建配置。

## 故障 Present 复核

复用 `tmp/docs-artifacts/task_7eeea119/miyu-after-click-present-summary.json` 与 `miyu-after-click-present.csv`。摘要 SHA-256 为 `ffd9cdee46aeae815b7aaa2fbd0a07654c99439c4fb278d0a0774c690bdd38f1`。CSV SHA-256 为 `86523209237553876c1d206e86e93b3522bc0cca99be379d5276edbe2a87aad4`，与摘要匹配。Python 复核退出 0，按列取中位数、最近秩 p95 和 `1000 / mean(MsBetweenPresents)`。

| 指标 | 样本 | p50（ms） | p95（ms） |
| --- | ---: | ---: | ---: |
| Present 间隔（`MsBetweenPresents`，1.163972 FPS） | 21 | 854.6378 | 906.3752 |
| PresentMon CPU Busy | 21 | 854.5418 | 906.2796 |
| PresentMon GPU Busy | 21 | 3.1626 | 3.2707 |
| Present API 耗时 | 21 | 0.0965 | 0.1208 |

- 既有记录在点击后采集，时间为 11:21:10.604–11:21:31.188（+08:00），会话 1 的 42 次前台抽样均为 PID 16348。原命令 `PresentMon-2.6.1-x64.exe --process_id 16348 --timed 20 --terminate_after_timed --output_file <csv> --no_console_stats` 退出 0。CSV 的 21 条原始记录均为交换链 `0x1AE11FE8BC0`、`DXGI`、`Composed: Flip`。
- 点击目标、工程场景文件、视口尺寸及 Scene/Game 标签未写入原始采样。交换链无法支持 Scene/Game 归属，逐帧数据保留原序。历史清单列出 AMD Radeon RX 5700 XT（驱动 32.0.21030.2001）和虚拟显示适配器，PID 的实际 adapter 和渲染后端尚未取得。DXGI 是 PresentMon 观测到的 Present runtime。
- 帧间隔 p50 为 854.64 ms，同批 Present API 与 GPU Busy 的 p50 分别为 0.10 ms、3.16 ms。主程序可据此优先定位 Present 调用之前的帧主循环，并用采样栈确认具体线程和调用路径。

## 实际执行

| 项目 | 命令与退出码 | 结果 |
| --- | --- | --- |
| Scene 离屏 | `me-editor.exe --nographics --capture-editor <out>/ef80ade-scene.png --width 1600 --height 900` → 0 | DESKTOP-LRV0OVI，内置抓帧场景，AMD Radeon RX 6800 XT / Vulkan，单次抓帧 1600×900 |
| Game 离屏 | 同一候选运行 `me-editor.exe --nographics --capture-editor <out>/ef80ade-game.png --width 1600 --height 900 --game-tab --playing` → 0 | 同一环境，切换 Game 并启用 Play，单次抓帧 1600×900 |
| WPR 配置解析 | `wpr -profiledetails <out>/mengine-cpu.wprp!MEngineCPU` → 0 | 内存模式，256 × 256 KiB 缓冲，`SampledProfile` 栈、进程线程、模块装载事件 |
| 后台采样脚本静态及错机保护 | PowerShell Parser 无语法错误。`powershell -NoProfile -File <out>/capture-miyu-cpu.ps1 -OutputDirectory <out>` → 20 | 当前机器触发错机保护，未开始 WPR 录制 |

`<out>` 为共享仓库根下 `tmp/docs-artifacts/task_dfd91849/`。该目录存放 `offscreen.json`（完整命令与退出码）、两份抓帧及其日志、`mengine-cpu.wprp`、`wpr-profiledetails.log`、`capture-miyu-cpu.ps1`。离屏用例无桌面 Present，进程耗时仅记录在 `offscreen.json`。

上一轮多配置 WPR 跟踪的停止回执 `tmp/docs-artifacts/task_7eeea119/cloudlan-miyu-after-click-wpr-stop-check.json` 记录 ETL 4,423,942,144 字节，丢事件 41,470,400。CloudLan 作业退出 0，栈有效性未通过。

## 尚缺实测与条件

| 缺项 | 实测条件 |
| --- | --- |
| 现场前台复核、有效 CPU 栈 | 当前会话在 DESKTOP-LRV0OVI，本机查询 16348 无结果。已有 CloudLan 配置在当前会话解密返回“数据无效”，`Test-NetConnection 10.66.0.4 -Port 22` 返回 False。需要恢复到 MIYU 会话 1 的授权后台执行。脚本核对 PID、EXE 哈希与前台，采 6 秒后停止自身命名 WPR 会话。完成后验 ETL 丢失事件、PID 16348 的采样数和可用调用栈，并保留符号解析状态。 |
| 工程场景、视口、操作和实际 GPU／后端 | 需要在原现场读取当前工程、场景、活动标签和视口尺寸，取该进程的适配器日志及构建溯源。脚本能记录窗口客户区，Scene/Game 视口须另行核验。 |
| Scene／Game 各自故障与正常对照的逐帧 Present、FPS、p50／p95 | 需要 MIYU 上对原场景的分视口前台取证。后台脚本可记录已就绪的前台状态、按 PID 采样。正常对照须先确认在同机加载同工程场景、视口与操作序列，并校验冻结 EXE SHA-256。现有 21 条故障记录缺标签，本机两张离屏帧无 Present 指标。 |
