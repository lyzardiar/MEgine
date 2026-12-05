# task_e2171de3 · SW-05 共享 Release 复验

## 本轮返工（集成基线 b994b1d）

**验收未通过，退回补探针及构建。** 当前 HEAD `b994b1db73c4fd50c5335c8353160b420085ff4c` 已包含修复 `a1c0ccf`，`origin/rewrite/v2` 为 `ec54a54b068b8c5e3315105944e832068375e73d`。共享候选 `26904f0` 与当前源码、Cargo.lock 不匹配，不可用于本轮签收；本轮没有匹配候选、帧或逐帧日志。

- 在 `crates/me-editor/src/headless_skinning_2d/swap.rs` 修正再次 Play F0 前选择组根、成员 Active 滚动，以及状态滚动后的 InspectorBody 边界断言。这些变更尚未编译或运行验证；F16 实际可见性仍需以抓帧核对。
- `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only`：退出 0，7 对资产、3 组网格、6 个探针帧，夹具聚合 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。
- `git diff --check`：退出 0。当前 Cargo.lock SHA-256 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。
- `cargo check --locked --offline -p me-editor --bin me-editor --message-format=short`：受管队列持续提示等待前置编译释放锁，等待超过两分钟后取消，退出 1；未开始编译，不能视作编译通过或失败。
- **仍缺：** 两档完整正反焦点链、Stop 焦点落点、按钮 `::` 子节点点击探针；须补全并合入后在匹配集成提交上通过受管队列构建和冻结 Editor／Player，执行两档抓帧核验 F14 组根、再次 Play F0 与 F16 两个拒绝区，再将候选及证据交 `task_657f81f8` 视觉复审。未唤醒该任务，因为输入尚不完整。

历史 `8ae893a` 诊断帧及日志位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_e2171de3/8ae893a/`，只适用于历史候选。`task_898e2a3c` 的通过结论只适用于 `92e9e49`，不覆盖本轮。

**结果：未整体验收通过。** 两档修复的自动断言通过；新增证据发现重新 Play 的组根帧取错实体、200 px 成员 F16 拒绝区未显示，全链焦点和子节点点击未覆盖。需要修复无头取证后重跑并交视觉复审。

## 候选和配置

主干 `c85ba264d8d3ca360a6eb38182b25df5a13e24cd` 已合入修复；候选源码 `8ae893aef4ed1f9598a4e16eea7996df5afb6c41` 在其基础上包含本单无头探针和前次记录，树 `0d3a76a6a99a2deb0b2764897e29be254dd0f0a4`。Release，native `x86_64-pc-windows-msvc`；Cargo.lock SHA-256 `6438a987dfca13b7aabe0214a3cb8574034ee5917209185e3fb4371d118d4f98`。原通过项及其适用范围见 `task_898e2a3c.md`。

候选 `G:/work/github/MEgine/tmp/shared-release-candidates/8ae893a/`：清单 SHA-256 `9e5856ada0efb1bfbb4fd308edd15fec0f8efc147a6662d03f600f1f7c8210ae`；Editor `03202856ba2d986720f2d295f9ae5ae58dc6e7fbdc82884076b8d41817561707`；Player `706aed782e87b3706005935fd750542c47b4f35694b59b37f5c4b97aae281502`；CLI `585aa94e489e206c2f46496bc1dee513613689797834d28b816f7ab5686b7bcb`。夹具聚合 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。

## 命令和结果

- `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli`：受管队列构建，退出 0，Release 编译 11 分 45 秒；仅有未使用代码警告。
- `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only`：退出 0，7 对资产、3 组网格、6 个探针帧。
- `crew-build -- python -B tmp/docs-artifacts/task_e2171de3/repro.py G:/work/github/MEgine/tmp/shared-release-candidates/8ae893a/me-editor.exe`：退出 0，四个 Editor 进程各退出 0；正常回放包含作者事务、Play／Stop 与现有状态断言。该脚本不检查完整焦点链或新增帧可见性，退出 0 不代表 SW-05 全部通过。
- 两档 `Select Root` 可用宽度分别为 64 和 170 px，文本宽度、局部 Tab／Shift+Tab 和 Enter 导航断言通过。两档缺失切片组根包含 Amber #202、缺失 999 原因、静态回退及正常 Green #101 Ready，脚本断言通过。
- F14 组根新增帧及日志包含 Cyan #201 和排队 Amber #202；F16 两档日志包含 Amber #202 和拒绝 #101／Sleeve #20。200 px 组根拒绝帧经图像抽检可见；成员拒绝帧图像抽检未显示拒绝文本，尽管控件树记录坐标 y=93／113，不能以坐标代替屏幕可见性。
- **失败：** `restart-f0-root` 在两档都仍是成员 Inspector（日志出现 `SkinSwap::Member::Active`）；200 px `restart-f0-member` 的 Active 坐标 y=906，画面高度仅 640，未取到可见目标。完整正反焦点链、Stop 焦点落点及按钮 `::` 子节点点击未被此探针覆盖。应修正选中项与滚动／裁剪取证，并为各状态补充全链断言及点击后重跑。

## 证据

共享目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_e2171de3/8ae893a/` 中有 `inspect/`、`inspect-narrow/`、`fault/`、`fault-narrow/` 的帧、`steps.jsonl` 和各进程日志。上述四个 steps SHA-256 依次为 `8b89a7c2d3136e4107df3810f13a8e65eb17d2ded8b313f32998bdb20b1fae08`、`67f5a69cc70615059648ac069c5980ee924d816532deb443f004f61c965df9b3`、`f70f60c17c725ef40e19abb50688e0debfb7f0a5a8525cbd151bb4771ac17a5d`、`b0661ca69ce9cd3a92f1a3f3a44d9e2eb3c11826bf5e3b402cf5743afee7756d`。未唤醒 `task_657f81f8`：其指定的完整取证尚未就绪。

## 后续候选核对

# task_e2171de3 · SW-05 共享 Release 复验

## 实际结果

未通过交付验收：本次没有取得与当前源码匹配的 Release 候选，未执行本轮 SW-05 复验。`task_898e2a3c` 的 SW-01～05 结论仅适用于其候选 `92e9e49b09e8b9963f34e18b61fb693235c19cfc`，不能替代修复后的本轮复验。

当前任务工作树 `5d24a95a3ae57cbd0c049b2c66b82cb534bdff41`，本地 `rewrite/v2` 和 `origin/rewrite/v2` 均为 `3d01ab103eb1432d5226363af9ebfa91fc6e4e05`；工作树包含修复 `a1c0ccf08b811f726fd2218869484a4f83525771`，相对主干 `crates/me-editor/src/headless_skinning_2d/swap.rs` 另有补帧探针。锁文件 SHA-256 `6438a987dfca13b7aabe0214a3cb8574034ee5917209185e3fb4371d118d4f98`。

共享候选 `8ae893aef4ed1f9598a4e16eea7996df5afb6c41` 包含修复，但与当前工作树在 Cargo 清单、锁文件及 `crates` 范围内有 192 个不同路径，不能用于当前候选签收。其清单和程序在 `G:/work/github/MEgine/tmp/shared-release-candidates/8ae893a/`；Editor SHA-256 `03202856ba2d986720f2d295f9ae5ae58dc6e7fbdc82884076b8d41817561707`，Player SHA-256 `706aed782e87b3706005935fd750542c47b4f35694b59b37f5c4b97aae281502`。旧的两档 inspect/fault 日志和帧在 `G:/work/github/MEgine/tmp/docs-artifacts/task_e2171de3/8ae893a/`，只能作历史诊断。

## 构建和待补证据

在任务工作树执行 `cargo build --release --locked --offline --message-format=short -p me-editor --bin me-editor -p me-player --bin me-player`，Cargo 受管代理输出“正在受管构建队列排队等待前置编译释放锁”，等待约四分钟未进入编译，取消后退出码 1。没有生成本轮 candidate.json、二进制或新帧。应检查构建队列并在当前集成源码上完成一次受管增量构建和冻结，记录二进制及清单指纹。

现有探针 `crates/me-editor/src/headless_skinning_2d/swap.rs` 已添加 F14 组根、F16 滚动和再次 Play F0 抓帧，但尚未覆盖完整双向焦点链、Stop 焦点落点及按钮 `::` 子节点命中；必须补足探针并在最终候选两档执行，核验 F16 组根与成员拒绝区均实际入镜、两处修复、F14 组根和再次 Play F0。之后将同一冻结 Editor、日志与抓帧交 task_657f81f8 视觉复审。不得据旧记录宣称本轮通过。

本次夹具 `assets/sprite-skinning-2d-swap/` 逐文件 SHA-256 清单位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_e2171de3/fixture-sha256.txt`，清单文件 SHA-256 `4803667b921a1b816b999cae12c0cb840e2d9f02b9ae12762f1ddcdc9d8df0c1`；未修改业务源码。未执行全库测试。

## 2026-12-05：补充探针的 Release 复验

**SW-05 自动复验通过；视觉复审待执行。** 集成主干 `998fd81a8a9063901abe24494fed57bfb0b9ca95` 含探针 `e4b14a8`；合入本单分支后源码提交 `4b194a27e10910e686a36a3667aba67b2e957109`。冲突文件采用已签收的上游完整探针。构建时与该主干的 Cargo、crates、assets 一致；构建期间主干继续前进，本结果只适用于本候选。历史 SW-01～05 通过范围仍见 `task_898e2a3c`，不扩展至本候选。

- `cargo build --locked --offline --release --message-format=short -p me-editor --bin me-editor -p me-player --bin me-player`：受管队列运行，退出 0；Release 编译 9 分 54 秒，Editor 和 Player 有未使用代码警告。Windows x86_64 MSVC，Cargo.lock SHA-256 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。
- 候选 `G:/work/github/MEgine/tmp/shared-release-candidates/4b194a2/`；`candidate.json` SHA-256 `08c8fa43dc8467635ce5ea09e71334db1731d62b4e77fe96844aa2a0d5a69032`；Editor `a89d1a80941273db6796eebfa83d49b692b196eecf181c39af88b7ba1a282476`；Player `812cbc31b17a05e668fa50e740d4bd66f1a90ed8acd2ed53e443e90173edf61d`。复制前后源和目标指纹一致。
- `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only`：退出 0；7 对资产、3 组网格、6 帧；夹具 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。
- `crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --editor-probes-only --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/4b194a2 --commit 4b194a27e10910e686a36a3667aba67b2e957109 --output tmp/docs-artifacts/task_e2171de3/4b194a2`：退出 0，两档 Editor 子进程各退出 0，3 项检查通过、0 失败。
- 340／200 px 各验证 125 步双向焦点、4 次按钮子节点点击，包含 Stop 和导航链；两档 F14 组根、再次 Play F0 组根与成员、F16 两个拒绝区，以及两处修复的自动断言均通过。拒绝区逐行边界及离屏像素检查通过，340／200 px 分别 3／4 行。该结论不代替视觉判读。
- 共享证据 `G:/work/github/MEgine/tmp/docs-artifacts/task_e2171de3/4b194a2/`：`inspect/`、`inspect-narrow/` 为原帧及逐步日志，另有两个进程日志和 `report.json`。报告 SHA-256 `44af7fd5e402e69a8a44c2cf70a276a5bde73bce13ff02096af84a74aecf80f3`；两档 `steps.jsonl` SHA-256 依次 `757f6832ef11e26f3fd848715ecf67237a7797b1cf62fefd976d3802449b2429`、`66a6d8449ea1770d933cffd7d8071a76f609066b07019761347bdba95f5f7d3d`。报告中的命令路径是原工作树，复制证据后帧与日志保留在共享目录。

待 `task_4c4dcd7d`／`task_657f81f8` 使用同一候选和上述原帧完成视觉复审；本单未执行其他 SW 项的跨端回归及全库测试。
