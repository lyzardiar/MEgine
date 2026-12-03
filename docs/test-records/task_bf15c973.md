# 区域定向力共享 Release 候选与双端对账

## 冻结候选

- 远端集成主线 `rewrite/v2` 和构建工作树均为 `a0bd5b8f71d9b4b527266d8ebc8c18cc114dd0b9`，包含物理与 Player 提交 `5375251` 及 Editor 提交 `ced1d69`。源码树为 `e06fc961e549b7def524ac6d87a147d4958e67f0`，`Cargo.lock` SHA-256 为 `34de31af7b926dd102274163795a568b1c149a336f2e14c3c63cdfe7a51e5a88`。
- 已有冻结清单无匹配。使用受管 Cargo 队列及继承的共享 `target/`，针对 Windows x64 MSVC 构建一次 Release，退出 0。输出相对主工作区 `G:/work/github/MEgine`。本任务只提交此记录。

| 文件（主工作区相对路径） | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/a0bd5b8/candidate.json` | `734e5c83797928e2313377d0f027a0f7ff61aa18a4e75a01817542cfebd7a655` |
| `tmp/shared-release-candidates/a0bd5b8/me-editor.exe` | `ee8deee454142ccd8e4ce9c6fc1f32bad024c1a07736818dc42b1d146bd45b07` |
| `tmp/shared-release-candidates/a0bd5b8/me-player.exe` | `e533ae89624398c1eb60605240f7319d429f83dc9afb0d7d10f1e9a1c4076b89` |

## 命令与结果

从集成工作树执行。以下 `$out` 在主工作区，原始日志、脚本和报告均保存在该路径。

```powershell
$root = 'G:/work/github/MEgine'
$out = "$root/tmp/docs-artifacts/task_bf15c973"
$release = "$root/tmp/shared-release-candidates/a0bd5b8"
$base = "$root/tmp/shared-release-candidates/57029e4"
$legacy = "$root/tmp/docs-artifacts/task_ad1bc98c/cooked"
$fixture = 'assets/physics-2d-area-force'
cargo build --release --locked --message-format=short -p me-editor -p me-player
& "$release/me-editor.exe" --nographics --verify-physics-2d-area-force "$out/editor" --area-force-project $fixture
& "$release/me-player.exe" --nographics --verify-physics-2d-area-force "$out/player" --area-force-project $fixture
python -B "$out/audit-area-force.py" "$out/editor/trace.json" "$out/player/trace.json" "$out/audit-area-force.json"
& "$base/me-player.exe" --nographics --project $legacy --physics-2d-mvp-report "$out/legacy-baseline.json"
& "$release/me-player.exe" --nographics --project $legacy --physics-2d-mvp-report "$out/legacy-candidate.json"
python -B "$out/audit-legacy.py" "$out/legacy-baseline.json" "$out/legacy-candidate.json" "$out/audit-legacy.json"
& "$base/me-editor.exe" --nographics --project "$out/legacy-ron-project" --hub-result "$out/legacy-ron-baseline-open.json"
& "$release/me-editor.exe" --nographics --project "$out/legacy-ron-project" --hub-result "$out/legacy-ron-candidate-open.json"
```

| 规格 | 退出码 | 结果 |
| --- | --- | --- |
| AF-01 | 两端各 0 | 入出区、双向碰撞层及组件层过滤、禁用恢复、移除、失活、改层和目标替换通过。组件拒绝保持接受轨 Trigger，两个碰撞掩码拒绝轨无 Trigger。 |
| AF-02 | 两端各 0 | U 形双臂重叠时单区域计一次。两个区域同向各贡献一次，速度符合叠加真值。 |
| AF-03 | 两端各 0 | 零力、拒绝、禁用、相消保持休眠。合格非零区域当步唤醒。缺口、Fixed、Kinematic、Sensor 无冲量。单步与同帧多步记录完全一致。 |
| AF-04 作者事务 | Editor 0 | 添加、删除、改角、掩码、撤销重做及保存重开通过。保存结果 135°、45 N、层 2/31。Play 内删除后 Stop 恢复 3 笔撤销、1 笔重做和脏标记。见 `editor/af04-authoring.json`。 |
| AF-04 旧归档 | 基线、候选与对账各 0 | 对同一 `MSCENE49` 运行 4 会话、360 求解步、1,820 份刚体采样（含 F0），姿态和速度逐轴差为 0，12 条 Trigger 及其他事件一致，两份完整报告字节一致。候选运行前后归档 SHA-256 为 `1cb682a99385a5fc9241a83b678b05b8ded31d1fd584d00f4f96b5ef002324fe`。基线二进制来自冻结清单 `57029e4`，其 Player 实际构建源为 `dd770ea`，与区域力落入主线前版本的物理、App 和 Player 源码无差异。 |
| AF-04 旧 RON 只读 | 两端启动对照与候选作者探针均 0 | 现有旧 RON 在两份 Editor 上均 Ready，测试副本与源文件 SHA-256 保持 `2f7abf5aea146189f57a6b0416739ccebe1117d4c53c3af9be442d714490981d`。候选作者探针额外执行 6 步后 Stop，文件指纹、干净标记以及组件缺省一致。 |
| AF-05 | 两端及独立对账各 0 | 每端 23 轨、127 采样。固定步、步长、稳定 ID、动作、贡献数、睡眠及 Trigger 精确一致。逐轴真值最大误差约 0.000001 m/s，跨端 0 m/s。公共夹具中的五个只读文件哈希在执行前后均一致。 |

两端 `trace.json` SHA-256 均为 `34f972141feba7d07494b6d7ad33ed591bfc0c5a12198de4adc113b91991fa7a`。独立对账 `audit-area-force.json` 为 `66bb72657d30448aedcd699e30a51650e1afd36b2ab625f56cea7508370035d3`，旧归档对账 `audit-legacy.json` 为 `2d08ba1f3a413c0d017d09b292186d4d3be72196a9f0b0a4d3f1c7614cea213a`。

## 待补证据

AF-04 继续补齐旧 RON 对应的固定步姿态、速度和 Trigger 证据，以及当前冻结候选的 Inspector 和 Scene 离屏画面。前序无窗口 UI 树记录见 `task_3cf99103.md`。原始走查文件留在主工作区 `tmp/docs-artifacts/`。
