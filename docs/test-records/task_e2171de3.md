# task_e2171de3 · SW-05 共享 Release 复验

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
