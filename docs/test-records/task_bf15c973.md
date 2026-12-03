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

## AF-04 子单复核与冻结画面

复核远端主线已前进到 `db308b1800f9db75e022586c533b562dfaa7e9f9`。依照同一集成候选验收范围继续使用 `a0bd5b8`。锁文件、区域力物理与探针、相关 Inspector/Scene 路径和两套夹具在上述两次提交间无变更。重新核验冻结清单和二进制 SHA-256 一致，本轮无重复 Release 构建。

- 旧 RON 桥接通过。子单 `subtask_f495f9da` 执行 `cargo test -q -p me-scene area_force_v49_and_legacy_ron_decode_without_component -- --nocapture`，退出 0，目标测试 1 通过、0 失败。旧 RON 与由其编码的 v49 各跑 60 步，稳定 ID 4 的位置、角度、线速度和逐步 Trigger 相等且 Trigger 非空。输入及历史 Cook 指纹均与本单对账一致。跨版本 360 步比较使用历史 Cook 包。60 步桥接覆盖单一刚体，使用当前 `me-scene`，生成的归档未验证与历史 Cook 输出字节相同。详见 `tmp/docs-artifacts/subtask_f495f9da/report.md`。
- 子单 `subtask_f17693e3` 用冻结 Editor 抓取 Scene Ready 和停靠 Game，均为 1600×900、DPI 1、退出 0。Scene 显示青色实线箭头与 Sensor 轮廓，Game 渲染场景内容且隐藏箭头与轮廓。原图、命令和日志见 `subtask_f17693e3.md` 及 `tmp/docs-artifacts/subtask_f17693e3/`。
- 本轮增加零力和缺少 Collider 两份临时场景，原始夹具保持原哈希。冻结 Editor 两次抓帧退出 0。零力保留 Sensor 轮廓，方向预览切换为灰色虚线；缺少 Collider 显示警告且隐藏箭头。三态抽检图 `scene-review.jpg` 的 SHA-256 为 `c411450df47a201cff876bcfb20bab41c7b14c1e194bf9161d41f8f4e922c353`。
- 冻结 Player 在 Box 和 Concave 上各离屏抓 F1，退出均为 0。像素审计退出 0，图像分别包含 6,006 和 6,084 个橙色目标像素，其余全部为背景，无箭头或线框像素。这复核了子单日志中的 `draws=0`，该统计值对应的抓帧仍有可见 2D 内容。详见 `audit-player-visual.json`，SHA-256 为 `297231121da42360a63f6b45f1eee9feaf51beF19fa639c9cc64c1b60570e934`。
- 300/280/200 逻辑 px 布局、正逆 Tab、Layer 31、取消回焦、单事务和九态优先级沿用 `subtask_5ce8ba39.md` 的 3 项无窗口 UI 树测试。两锚点、两档相机、36 逻辑 px 箭杆、撤销重做、取消选择、Gizmos、Scene 3D 和最大化 Game 沿用 `subtask_05b30800.md` 的 5 项树断言。冻结件本轮画面覆盖上述三态与停靠 Game，不包含窄栏键盘回放、两锚点像素矩阵及其余状态逐帧截图。子单 Editor 定向单测在受管队列等待后中止，未产出新通过记录。没有观察到业务失败。

补充抓帧命令使用主工作区 `$out` 中保留的场景和脚本，所有原始证据位于 `tmp/docs-artifacts/`。

```powershell
foreach ($state in 'zero', 'no-sensor') {
    & "$release/me-editor.exe" --capture-editor "$out/scene-$state.png" --mscene "$out/scene-$state.mscene.ron" --select 'Directional Sensor' --width 1600 --height 900 --dpi-scale 1
}
& "$release/me-player.exe" --project $fixture --scene assets/scenes/Main.mscene.ron --width 960 --height 540 --frames 1 --headless-capture "$out/player-box-1.png"
& "$release/me-player.exe" --project $fixture --scene assets/scenes/Concave.mscene.ron --width 960 --height 540 --frames 1 --headless-capture "$out/player-concave-1.png"
python -B "$out/audit-player-visual.py" $out
```
