# task_26eba7bc · Input Actions 标准宽窗、200 px 与运行态走查

按 `docs/designs/input-action-bindings-ue.md` §2–6 走查。冻结候选 `28016e3` 的 IAB-01、IAB-07～12 离屏复审通过。首轮 `14c7e3c` 的操作通过项、宽窗与运行态反馈失败项保留在本文。IAB-DESK-01 单列设备与桌面待验条件。

## 整改复审｜共享 Release 28016e3

复用 QA `87bd2eb` 在 `docs/test-records/task_2d90962b.md` 签收的候选 `28016e38e00e8e046356016c475e335ce81f3bf0`。本轮复算清单和 Editor／Player／CLI 指纹 4/4 一致，验收索引的原件 260/260 一致。清单 SHA-256 `9ea89ee0a79e016bf6036c48cbb5e364ca7ec15547006af15a7aae98af78f57f`，Editor SHA-256 `1309630912295a5a210d8f709ae696b01ec797872a3bf8697cbee44c0cf585ab`，QA 索引 SHA-256 `69d144193e3f21ba87b2e6418ba726e69782b6383e5116f10d09ff842a4bc3d3`。

先用冻结 Editor 的真实命令分发和控件输入重跑 `OpenProjectSettingsBtn` → `SettingsCat_Input`，再打开 `Win_InputActions` 的 200 px 停靠布局。抽检新抓的宽窗和停靠原帧裁图。运行态抽检签收的 Player 原帧，并结合本轮 Editor Canvas 重放、双端事件及文件回执复核。同候选两档 `1280×720`、`1024×768` 的 Editor／Player F01～F18 各 18/18，四组退出 0。Player 冲突及恢复专项 14/14，超时及重新响应 4/4，均退出 0。以下路径中的 `run-*` 是每次 Editor 运行生成的回执目录。

| 用例 | 操作、状态与证据 | 28016e3 判定 |
| --- | --- | --- |
| IAB-01 | 用 Edit → Project Settings → Input Actions 进入旧工程。Tab／Shift+Tab 在分类与建档按钮间流转，Enter 建档。默认 `720×470` 的 `iab-01/settings-wide.png` 显示左侧独立动作组、右侧动作名和主副槽同排。选 UI 组，点 Pause 主槽后按 I，`settings-wide-conflict.png` 三个选项同排且中心命中。再由 Window → Input Actions 和 Project 配置行流转共享草稿，验证 `Jump/2` 描红拒存、`Dash` 的 ShiftLeft／Mouse Right 双槽及 Ctrl+Z/Y/S。建档前零写入，保存无 `.meta`，场景脏标记和历史隔离。 | 通过。确认原宽窗失败已修正。 |
| IAB-07 | 点 Jump 主槽。`arena-listening.png` 与 Player `feedback-scaled/listening.png` 显示粉色槽框、输入提示和取消入口。Editor 断言 2 px 零圆角倒计时与初始填充。F14 Escape 保留 Space，Pause 零触发。Editor 在 11 s 断言 timeout 文案及倒计时收起，Player `timeout/timeout.png` 的提示区两档检出 693／598 个琥珀像素，F14 对照均为 0，随后 Space 恢复触发。本轮另用 Player 点槽后录 `ControlLeft+E` 与鼠标右键，得到 `Ctrl + E`／`Mouse Right`，捕键帧零动作。 | 通过。已可区分主动取消与超时。 |
| IAB-08 | 对 Jump 主槽监听后按 E。`arena-conflict.png` 与 Player `f15.png` 显示 Gameplay/Interact 主槽占用和卡内三选项，拒绝态 Jump/Interact 保持 Space/E。按 Escape 或点击 Cancel 保留原值，互换得到 E/Space，单次点击 Unbind Other & Bind 得到 E/Unbound。Player 对应实参和断言见 `feedback-scaled/conflict-{cancel,swap,replace}.log`。 | 通过。卡内夺取事务可直接完成。 |
| IAB-09 | 点 Jump 主槽，F16 按 K 并保存覆盖。`arena-completed.png` 和 Player `f16.png` 显示 K、绿框、青色覆盖条与标记、默认 Space 对照和槽级恢复钮。F16 零 Jump，Player `f17-keys.log` 分帧验证松开 K、旧 Space 静默，重按 K 恰为 Started／Released。 | 通过。 |
| IAB-10 | 用 F16 快照启动新 Player，`reopen.png` 首帧显示 K、覆盖标记和默认 Space；`reopen.log` 验证 K 立即触发。以坏档 `broken_ron(((` 启动，`corrupt-check.png` 有琥珀回退提示，进程退出 0，恰一条告警，坏档原文保留，Space 恢复。工程源配置及 QA 副本 SHA-256 均为 `c4b7d3f8d7880123bcb4b977cdacba788df5fcfc4f96ea7b1fc7383f98ae1379`。 | 通过。 |
| IAB-11 | 从同一 K 快照分别执行槽级、动作级和全部恢复，补核动作组恢复。`arena-restored.png` 与 Player `full.png` 显示回到 Space，覆盖条和槽级恢复钮消隐。Player 逐键确认 K 失效、Space 恢复且覆盖文件为空。Editor Play 重绑及槽级恢复后 Stop，恢复作者草稿和场景脏标记，清空运行沙箱。 | 通过。 |
| IAB-12 | 固定停靠栏 200 px。`iab-12/dock-200-{listening,conflict,picker}.png` 对应三子行、监听、冲突和 picker。Tab 到槽后 Enter／Space 保持监听，下一次按 J 才录入并可保存。实时矩形探针确认主按钮 122 px、父框横界、可交互按钮两两零重叠且中心全命中、倒计时 2 px 直角、覆盖条直角。冲突卡三按钮纵排，Escape 回同一捕键钮；打开 picker 验证 192 px 夹紧及条目命中，再以 Escape 关闭。3 px 覆盖条及 `172×22 px` 纵排按钮尺寸由同冻结源码核对。 | 通过。动态状态已有同候选原帧与断言。 |

### 复现与产物

- 冻结候选根目录为 `G:/work/github/MEgine/tmp/shared-release-candidates/28016e3/`。QA 原始回执根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/28016e3/`，含 `editor/`、`player/` 和 `evidence-sha256.txt`。保留 QA 首轮 1024×768 坐标缩放错误退出 1 的记录，使用缩放修正后的 `feedback-scaled-summary.log` 14/14 回执判定。
- 本轮产物在任务工作树 `tmp/docs-artifacts/task_26eba7bc/28016e3/`。`editor-1280/run-*/` 保存新抓原帧及交互回执，`editor-visual.jpg`、`player-visual.jpg` 是两张抽检裁图，`review.log` 列出核对的原帧指纹。补充 Player 的原始命令、退出码及检查点记录在 `modifier.log`、`mouse.log`。独立工程第一次缺场景夹具，第二次缺共享 Sprite 与 `.meta`，均退出 1。复制两套夹具后补测 2/2、退出 0。

```powershell
$c = 'G:/work/github/MEgine/tmp/shared-release-candidates/28016e3'
$o = 'tmp/docs-artifacts/task_26eba7bc/28016e3'
& "$c/me-editor.exe" --nographics --verify-input-actions "$o/editor-1280" --capture-input-actions-ui --width 1280 --height 720
python -B "$o/review.py"
python -B "$o/player-supplement.py"
```

三条命令最终均退出 0。`editor-1280.log`、`review.log`、`player-supplement.log` 的 SHA-256 依次为 `261ec39dc223b97a99f438582a87ec333eb5b374f1d0d20deff7f7ddee02743a4`、`3a2c40424147f162a9d6c5ae9470f305bb879404aed0f95ece23a07d7db12922`、`2fc79f3b20c9470c3bd27cb0fb9f8bfc27c9ba6f348116c708f8700336dcf215`。本单只更新本分片，未重编、打包或执行全量批次。

### IAB-DESK-01｜设备与桌面待验

原生适配层 7/7 与生产解析 1/1 继承 `21a1eaf` 的原始归属。冻结 `28016e3` 的双端 F11 已覆盖应用侧 IME 预编辑、提交 ` 你好`、Escape 退焦和游戏动作屏蔽。真实键盘防鬼键待接入目标实体键盘，由操作者物理同按目标组合。系统 IME 候选窗跟随待使用可交互 Windows 桌面，启用真实中文 IME 并观察候选窗与输入光标位置。两项本轮无实测；离屏项已完成。

## 首轮留档｜共享 Release 14c7e3c

操作断言通过，标准宽窗排布及运行态反馈验收失败。以下复现和修复建议记录首轮发现。

## 候选与证据定位

- 在 `G:/work/github/MEgine/tmp/shared-release-candidates/14c7e3c/` 复算 Windows x64 Release 候选 `14c7e3ce230a01c194c241914e0e41091c62ad25` 的清单 `f51862ff2f89bf602de6e3b8366b9a9e2744b130cdfda69d673d1940cc8c4588`、Editor `44deecf6e2a4f63a22da2d0327d36074137c4dc6921e6708eac8769f5b0f695f`、Player `e5021bd546f3329137e1e0e9f645b3d3eeda28fa89bdd6eaaa726071a0b37114` 和 CLI `c0f46957eecfb88b7cc4fb62a26c3387d48ef4cada797caa691a119a10837f07`，均与清单相符。
- 以下 `$qa` 为主工作区 `tmp/docs-artifacts/testing-batches/input-action-bindings/`，`$out` 为其 `task_26eba7bc/` 子目录。复核 QA `81aea4c` 的 `docs/test-records/task_f22d7740.md`。`14c7e3c-1280/` 与 `14c7e3c-1024/` 的 `editor.log`、`full.log` 各退出 0，F01–F18 四组各 18/18。两档 `reopen.log` 均退出 0，RB-REOPEN 通过。两份 `editor-authoring.txt` 同为 `6e03af92acecb7624cb3718e7a60477b86874cb08f708d35d2676691cd703516`。
- 继承 `21a1eaf` 的 `native-21a1eaf.log` 原生适配层 7/7 和 `platform-21a1eaf.log` 生产解析 1/1。Player 指纹相同，保留各项原候选归属。原生适配层回执覆盖 winit 鼠标五键、焦点、IME 事件与键盘按放及连发字段入口。本单 Player 补测走 Canvas 离屏事件脚本，Editor 面板回执走控制器输入。

## 验收判定

| 用例 | 操作与同候选状态证据 | 判定 |
| --- | --- | --- |
| IAB-01 | 从 Edit 的 Project Settings 命令进入、点击 Input Actions。离屏检查旧工程只读横幅、零 `ProjectSettings/`、Tab 和 Shift+Tab、Enter 建档。由 Window 的 Input Actions 命令打开停靠面板，新增动作并输入 `Jump/2`，检查描红与拒存，再改为 `Dash`。点选 Project 配置行进入同源 Inspector，物理捕获 ShiftLeft、下拉选 Mouse Right，回 Settings 执行 Ctrl+Z/Y/S。`editor-authoring.txt` 证实双槽落盘、无 sidecar、场景 dirty 与历史隔离。冻结源码 `modal_windows.rs` 计算动作区 `720−166−37=517 px`，`input_actions_panel/layout.rs` 以动作区 `>=560 px` 进宽版，因此默认宽窗落入紧凑布局。 | 三入口与编辑通过。宽窗的独立组栏和主副槽单行表格失败。 |
| IAB-07 | 点 Reject `(130,190)`，按 Escape，`escape.png` 显示 `Canceled` 和 `Space`，F14 无动作。另起监听，推进 9500 ms 与 10001 ms，前者与 `listening.png` 相同，后者连同随后按 K 的截图均与 `escape.png` 逐字节一致，绑定仍为 Space。`modifier.log`、`mouse.log` 验证另起监听能捕获 `Ctrl + E`、`Mouse Right`，完成帧无动作。 | 取消、超时退出、组合键和鼠标捕键通过。运行 Canvas 只显示 `Listening` 或 `Canceled`，缺槽内提示、粉色描边、2 px 倒计时和可区分的琥珀超时提示。视觉失败。 |
| IAB-08 | Reject 后按 E，`conflict.png` 显示 `Conflict - Gameplay/Interact`，原绑定 Jump=Space、Interact=E。点击 Swap `(330,190)` 后按 E，`swap.log` 断言 Jump=E、Interact=Space。`unbind.log` 复现冲突后通过独立 `Btn_UnbindInteract` `(730,262)` 清空 Interact，再重启监听录 E。 | 冲突保护、原子 Swap 和显式解绑功能通过。运行 Canvas 缺冲突卡内的取消、互换与一键夺取，独立解绑再重绑需要两次操作。视觉与事务入口失败。 |
| IAB-09 | F16 录入 K 并保存，`f16.png` 显示 K 和 Completed。`rebind-neutral.log` 将按下 K、松开 K、旧 Space、新 K 拆至独立帧，前三帧零动作，重按 K 精确 Started、Released。 | 成功、持久化及防同帧误触发通过。运行 Canvas 采用独立 Custom 文本，缺槽内 3 px 青条、青点、随覆盖出现的还原入口和完成绿框。视觉失败。 |
| IAB-10 | 新 Player 用 F16 快照重开，`reopen.png`、`reopen.log` 证实 K 和默认值对比状态可读、K 当即触发。以 `broken_ron(((` 独立启动，`corrupt.log` 退出 0、恰一条 `CorruptInputOverrides`，Space 正常触发，坏档原文保留。QA 副本基线 SHA-256 始终为 `c4b7d3f8d7880123bcb4b977cdacba788df5fcfc4f96ea7b1fc7383f98ae1379`。 | 重开、损坏回退及基线保护通过。运行 Canvas 首帧缺 IAB-09 的槽内覆盖标记，视觉失败。 |
| IAB-11 | 每次载入同一 F16 快照。点单槽 `(130,262)`、单动作 `(330,262)`，以及 F18 全部恢复 `(530,190)`。`reset-slot.log`、`reset-action.log`、`reset-key-isolation.log` 验证回到 Space，K 失效、Space 恢复，覆盖文件归空。Editor IAB-12 点击 Play 面板还原，Stop 后恢复作者草稿，PLAY-STOP 验证场景干净与沙箱隔离。 | 三级恢复及沙箱通过。运行 Canvas 显示 Space 与默认文案，槽级恢复钮常驻，缺覆盖条和恢复钮随状态消隐，视觉失败。 |
| IAB-12 | 从 `Win_InputActions` 构建 200 px 停靠内容。冻结二进制的 `editor-authoring.txt` 验证 122 px 捕键钮、冲突和覆盖时即时父框横界、零按钮重叠及中心全命中、覆盖条零圆角。Tab 到捕键钮分别按 Enter、Space，保持监听，之后 J 才录入并能保存。录 I 触发冲突后 Escape 把焦点归还同一捕键钮。`inspector-200-asset.png` 的同源 Inspector 抽检可见三行结构、`Shift + E`、`Mouse Left` 和双槽。 | 冻结候选对应状态断言通过。按下述证据范围核对细条、冲突纵排及夹紧，动态停靠抓帧待程序补齐。 |

IAB-12 补充核对冻结源码的 `input_actions_panel/layout/{rows,overlays}.rs` 和 `input_actions_panel/tests.rs`，覆盖 184 px 净宽、三行偏移 0/24/48 px、3 px 覆盖条、2 px 倒计时、至多 4 px 细几何的零圆角、三个 172×22 px 冲突按钮纵排与 192 px picker 钳制在 200 px 内。相关代码与当前分支差异检查退出 0。历史定向 UiTree 回执 `subtask_f8dc8cfd.md` 记录普通态 24/24、冲突态 15/15 命中及监听、冲突、picker 的 Escape 焦点归还。冻结验收入口未逐项输出这些数字，历史测量保留原候选归属。冻结 `--capture-editor --modal settings` 抓得分类入口，选中的仍是默认 Quality/URP。冻结 `--verify-input-actions` 能选中 Input Actions 并执行动作，输出 UiTree 断言回执。200 px 冲突、计时及 picker 的动态像素证据尚缺。

## 复现、指纹与分派建议

```powershell
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/14c7e3c'
$qa = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/input-action-bindings'
$out = "$qa/task_26eba7bc"
# 在仓库根目录运行 Editor 正常命令和节点中心回放
& "$candidate/me-editor.exe" --nographics --verify-input-actions "$out/editor-repro" --width 1280 --height 720
# 使用 QA 夹具副本的正常配置文件入口抓同源 Inspector
Push-Location "$qa/14c7e3c-1280/project"
try {
    & "$candidate/me-editor.exe" --nographics --capture-editor "$out/settings-entry.png" --modal settings --width 1600 --height 1050
    & "$candidate/me-editor.exe" --nographics --capture-editor "$out/inspector-200-asset.png" --inspect-asset "$((Get-Location).Path)/ProjectSettings/InputActions.ron" --width 872 --height 960
} finally { Pop-Location }
# 补充运行态的实际命令在每份同名 .log 首行，也可批量复现
python -B "$out/replay.py" $out
python -B "$out/replay-extra.py" $out
```

本单上述有效抓帧均退出 0。最初用相对 `../ProjectSettings/InputActions.ron` 抓到通用 Inspector，改用工程配置绝对路径后抓到共享面板。两份 Player 脚本最终各退出 0，共 15/15 组通过。首次组合键脚本将物理键拼为 `CtrlLeft`，解析退出 1。改为 `ControlLeft` 后通过。原始命令及退出码见 `editor-capture-status.txt`、各 `.log` 和 `player*-status.txt`。超时及 Escape 原帧共有 SHA-256 `260961b4c94c20865ca824671563f6823080b1a1af8acdf026c8a5f873cd572d`。同源 Inspector 原帧 SHA-256 `119a603550970cd64794e47a093c6fec525340f502cb91e3020fc3fe57c75e9e`。本地目检裁图为 `inspector-review.jpg` 与 `runtime-review.jpg`。

请制作人派程序修正默认设置窗响应式选择，并补齐运行 Canvas 的监听、取消原因、冲突事务和覆盖/恢复视觉状态。下一共享候选需提供正常入口的离屏交互抓帧，至少输出宽窗编辑与冲突、200 px 停靠监听/冲突/picker，以及运行态成功/恢复各帧。实测涉及 `crates/me-editor/src/{headless.rs,headless_input_actions.rs,input_actions_editor_checks.rs,modal_windows.rs,input_actions_panel/}`、`assets/input-action-bindings/{scenes/ActionArena.mscene.ron,Scripts/ActionArenaController.js,repros/action-truth.ron}` 与 `scripts/run-input-action-truth.py`。本单未编译、打包或重跑跨包回归。

`IAB-DESK-01` 单列人工复验。真实防鬼键需要实体目标键盘及物理多键同按，系统级中文候选窗跟随需要交互桌面和激活的系统 IME。本环境仅使用无头窗口及合成事件；F11 已覆盖应用侧预编辑、提交 ` 你好`、Escape 退焦和动作屏蔽，桌面候选窗定位与硬件行为未执行。
