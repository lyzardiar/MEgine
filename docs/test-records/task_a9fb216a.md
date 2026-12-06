# task_a9fb216a 虚拟列表 Player 双尺寸验收

结论：通过。复用 Windows x86_64 MSVC Release、默认特性候选 `ef80ade4783c7f752196ebc5abb35b54abf4817b`，tree `6dae9cbdfdb7c7cc2de8e13fc736979ddd81e9c0`。候选清单 SHA-256 `8b08818a56539d7e7342f5fc0ed6a074de70f64b70d471a739b25607d56a7c24`，Player SHA-256 `61d751587f65b670b54f1e6d506ca652015dedad1b90d22cd9cfb3905c4fc7eb`。候选位于 `G:/work/github/MEgine/tmp/shared-release-candidates/ef80ade/`。当前工作树的锁文件、Cargo.toml、夹具及采集和对账脚本与候选无差异（`git diff --quiet ef80ade HEAD -- Cargo.toml Cargo.lock assets/canvas-virtual-list scripts/collect-canvas-virtual-list.py scripts/verify-canvas-virtual-list.py scripts/canvas-virtual-list-truth.json`，退出 0）。不涉及业务源码变更。

证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/ef80ade/player/`，以下相对该目录。`python -B <证据根目录>/run.py` 复制原始夹具到两份隔离工程，分别运行冻结 Player 并采集；两档 Player 和采集器均退出 0。完整命令分别保存在 `1280x720/` 和 `1024x768/` 的 `replay.command.json`、`collect.command.json`；原始日志、退出码、F19 与最终 PNG 保存在同一目录，采集 report/probe 在 `collected/`。

- 两档原始夹具逐帧 F00～F33 均有观察及 PASS；F06、F16、F21 三次目标 RowIdentityStale 场景及后续零误触均通过（F16 的累计取消数为 3，另含夹具此前取消）。
- F19 画幅分别为 1280×720、1024×768，图像独立读取的三点 RGBA 均为绿 `[0,255,0,255]`、黑 `[0,0,0,255]`、青 `[0,255,255,255]`；回放命中 `Underlay_GuardBtn`。`python -B <证据根目录>/check.py` 退出 0。
- F27 回调 `row_0002/index=0`；F30 点击数不增加；F33 点击数增加一次，回调 `row_0000/index=2`，两档均通过。
- `scripts/verify-canvas-virtual-list.py` 联合同候选 Editor 的 report/probe 和本次 Player report/probe 核对真值表，退出 0，四组各 28 帧通过；输出 `reconcile.log`、`reconcile.exit`。F28～F33 使用 Player 夹具内检查点与日志核对，不属于该 28 帧对账脚本范围。

证据指纹：`fingerprints.json` SHA-256 `14cb3f5244e3f3bfac4367446f2e64769b0709d8ed86fd09c1c09134a04702d9`，记录原始日志、两张 F19 PNG、采集报告等 23 文件的 SHA-256。1280×720 日志 `17c967ae062bca92bbf7e68724490faa8db97096e78809820ccf98f577ec0c09`，1024×768 日志 `c4e894fb884589ab3d3dcc5b038b0fbbea826215d06b777afd1d4b9ae5d4380c`。本范围未发现失败项；Editor 回执引用同候选上游结果，不扩大本单结论。
