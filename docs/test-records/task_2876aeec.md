# task_2876aeec · 2D 虚拟相机 Release 双端验收

**结论**　共享 Release 已冻结。虚拟相机 VC-01～05 整体验收失败。相机栈 CS-01／03／05／06 共 46/46 通过，含 CS-01 对原始抓帧的独立复核。`task_fba18cd8` 尚未达到通过移交条件。

## 候选与复用范围

本批冻结时 `rewrite/v2` 为 `f7377eb01edb36b809d66f7d5abd8a369392f236`，包含实现 `17b618f` 与夹具 `b57c95e`。共享目录当时无同源候选。通过受管队列，使用 `G:/work/github/MEgine/target` 增量编译一次，冻结脚本核对了构建前后源码和锁文件身份。构建和冻结退出 0，Cargo 用时 8 分 02 秒，含排队和冻结共 521.74 秒。所有回放与补测复用这一组二进制。

交付时远端 `rewrite/v2` 已推进到 `fc3bc3d278ec63a22931ed5d08fcb6037b8ffe6b`，与冻结批次相比含后续 Canvas SpriteSwap 源码与资产差异，`Cargo.lock`、`Cargo.toml` 与 `.cargo` 无差异。本记录的实测范围为 `f7377eb`。

候选目录 `G:/work/github/MEgine/tmp/shared-release-candidates/f7377eb/`，配置为宿主 `x86_64-pc-windows-msvc`、Release、`--locked`，Git tree 为 `7c33ab5054ee8d141e815a5a6f4ad0bdcb7226d9`。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `48edfa4c7fcde028d2ec410d067a0eaf72cb104ea998717461a6901af0a9f954` |
| `me-editor.exe` | `cfae1035ae930cb0bdeb695a0b55c5ae7f789e01c4e5fad819a40836a36f69ac` |
| `me-player.exe` | `b0845b24590243eaab898ff8c384de591cb1b4e1fbcc5b0450904562fb89a1b3` |
| `Cargo.lock` | `409ae2d985ef132794c1cb53524617f948264a4442a92bbdd0194a8f9cff64fe` |

## 虚拟相机逐项结果

`docs/designs/camera-virtual-2d.md` §4–5 为验收依据。原驱动离线预检退出 0，生成 21 个用例、134 帧输入。正式回放退出 1，39 次宿主启动均在加载 RON 阶段失败，首个缺失字段为 `Camera3D.fov_y_degrees`。VC-05 Player 因未生成保存件而未启动。补测只在临时目录给 RON 写入缺失的 `fov_y_degrees`、`near`、`far`、`active`，保留冻结二进制和原真值。补测总退出 1，结果如下。

| 用例 | 判定 | 实测 |
| --- | --- | --- |
| VC-01 选举与生命周期 | 部分通过 | 两端两档视口各 15 帧取景真值通过，AB/BA 同分首帧、Base 失效恢复及 Pixel Perfect 各端通过。`VC-01-slot-reuse` 两端均退出 1，探针报告替换实体未重用已删除 ECS 索引并取得新代次。槽位防误绑因此未完成验证。 |
| VC-02 步进与打断 | 补测通过 | 两端逐帧取景、硬切、零固定步与两固定步、源丢失、暂停／单步／Stop 均通过。 |
| VC-03 双端投影 | 补测通过 | 双端逐端核对 Base、位姿与正交半高，两档投影与实际标记像素通过。F3/F4 的世界标记分别落在 `320×180` 的 `(190,90)`、`400×240` 的 `(240,120)`，独立 Resize 变体通过。 |
| VC-04 合成与输入 | 失败 | Overlay 对照次序与掩码通过。虚拟驱动 `VC-04-stack` 两端 F2 中心 RGB `[137,188,0]`，规格为 `[137,188,137]`。WorldSpace 跨切镜捕获及失效取消逐端通过。归属用例 F0 两端均实际命中 Overlay A 控件 `121`，规格期望 Overlay B 控件 `123`，夹具期望事件的 `camera_id` 另需由 `null` 纠正为 `40`。Q 四点原夹具漏填 `focused_color`，白色受默认焦点染色。临时补白后 Q 对照、虚拟驱动及大视口均双端通过，Resize 取消变体 Editor 通过，Player F1 零尺寸回执 `base_id=null`，规格驱动期望 `1`。 |
| VC-05 Inspector 与保存 | 失败 | 完整 Editor 回放在 F14 Legacy 加载退出 1，`unsupported scene schema version 1`，后续 Prefab 未执行。独立补测见下。 |

逐端检查通过后，驱动在 `VC-01-base-and-pixel-perfect` F1 和 `VC-04-world-capture` F5 对账时把双端相等的 `null` 投影传入向量比较，产生两项汇总器失败。两项逐端真值通过，原对账未完成。

### VC-05 独立补证

- 以原输入 F0–F13 无头运行 Editor，宿主退出 0。直接对原状态真值通过 13/14。选择 Base、预演 0／2／4 步、优先级提交、时长拖改、Undo／Redo、Esc、保存重开、Play／Stop、引用删除及 Undo 恢复绑定均通过对应断言。F13 往返回执的 RON 与二进制均为优先级 `[10,null]`，期望 `[10,11]`。F12 Undo 后的回执已出现同一差异，原断言此帧只检查绑定。完整 16 帧回放中 Legacy 探针把场景写成版本 1，loader 拒绝该版本。独立跳过 Legacy 重跑，Prefab／复制的独立 ID 与引用重映射通过，Legacy 仍失败。
- Inspector 专项离屏图为 `1600×900` RGBA。Editor 的逐帧 `frame-000.png` 实际为 `400×225` RGBA，声明的验收尺寸为 `320×180`，原像素检查因此失败。诊断回执单独核对状态、输入摘要及实际图像元数据。
- 从上述 Editor 补测取得保存件，验证原始字节 SHA-256 为 `abd095a64c1bc2637d9c80748ca3f0a4011b50cc5d385e8a7598bc4ad30c4e68`，交由同一候选 Player，宿主退出 0，逐帧原真值与像素格式检查通过。

## 相机栈回归

按 `docs/designs/camera-stack-2d.md` §5，复用同候选验证 CS-01／03／05／06。CS-03 6/6，CS-05 12/12，CS-06 12/12。CS-01 原始 16 个宿主均退出 0，汇总器因历史基线使用 `members`、`layer_masks` 而读取不存在的 `snapshots`，整体退出 1。对同一批原始抓帧和事件重新核验相机顺序、掩码、Clear/Load、采样与整图差，CS-01 补审 16/16，退出 0，整图最大通道差为 0。

## 复现命令与证据

在任务 Worktree 执行。候选构建命令在冻结脚本内执行，下面的回放命令为已冻结产物的消费入口。原驱动要求工作树中的源码、锁文件、目标配置及夹具与候选一致，复跑原批次时使用 `f7377eb` 对应的源码。诊断脚本固定清单与双端指纹，回放原批次并核对驱动本身的源码字节。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35'
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/f7377eb'
# 已执行一次的受管冻结脚本，内部命令为 cargo build --release --locked -p me-editor -p me-player --message-format=short
crew-build -- powershell -NoProfile -ExecutionPolicy Bypass -File "$proof/freeze-f7377eb.ps1"
python -B scripts/verify-virtual-camera-2d.py --preflight --output "$proof"
python -B scripts/verify-virtual-camera-2d.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --candidate "$candidate/candidate.json" --output "$proof"
python "$proof/diagnose-vc-camera-schema.py"
python "$proof/diagnose-vc-focus.py"
python "$proof/diagnose-vc-inspector-prefix.py"
python "$proof/audit-vc-inspector.py"
python "$proof/replay-camera-stack-cs.py" --candidate "$candidate/candidate.json" --output "$proof"
python "$proof/audit-cs01-captures.py"
```

下表路径均相对于 `$proof`。宿主的完整 `argv`、退出码、场景与逐帧证据指纹见对应回执。补审脚本读取本批固定的原始回执目录。Inspector 的输入记录为 `vc-inspector-prefix-5e17b1aa/fixtures/VC-05-editor.json`，逐帧 Inspector 状态及 PNG 同在 `vc-inspector-prefix-5e17b1aa/VC-05-editor/editor/`。

| 回执或产物 | SHA-256 |
| --- | --- |
| `run-3ec6d47b1dbb/receipt.json` | `1d4a049094ac43d11571408e21f049610d16dfb8e73b7188a11315f1953f9507` |
| `run-a04ce6e766b5/receipt.json` | `444985cba062e4e9f750d370db6c7725643d003acaa17323413db1abf35b917d` |
| `vc-camera-schema-d8a92ea3/receipt.json` | `74548d9451905ca37b7cfd04a47bef83c44b3361aad4cc6305ad73ebca0237b1` |
| `vc-focus-4bb7adf0/receipt.json` | `e4ea00a53f9f1111b6284890255c2844e55fc5d54e0574efe840f0fa3a40a022` |
| `vc-inspector-prefix-5e17b1aa/audit.json` | `451ab41d510272064c972524931c74b9588dbc288136efcc5da228ccc2f839c1` |
| `vc-inspector-prefix-5e17b1aa/VC-05-editor/editor/frames.json` | `5618142167f0ee5e1eadb5c74c9900152ddde0554d87f2c83fd5e307401dd7cf` |
| `vc-inspector-prefix-5e17b1aa/VC-05-editor/editor/inspector-preview_2.png` | `aa4a5a49895afc4f5c84f78816135376a3f1a38d47e18a6481beae9a2e56cc42` |
| `cs-regression-232fa5d0/receipt.json` | `604d336539fe921e4b5d4b23fcead206e2fd1d3b9da8b694f0e765a83f0ad848` |
| `cs-regression-232fa5d0/cs01-audit.json` | `ede0ee449666a41b1e09cba08d3bb9081b24139d2544022213df7b9f80b3d8a8` |

本任务提交路径为 `docs/test-records/task_2876aeec.md`。失败项目与原输入保留，待程序及夹具修复后以新冻结候选复验。

## 修复合入后的复验进度（2026-12-04）

当前集成提交 `f0c138efc51ac6b23af1b2facb529628fe937e9c` 含修复 `82cedb56bd6f0b8c9cfaf78bf4c67a9e1267f980`；验收源码、资产、锁文件及驱动与主干 `9b6f6a211bfecb6846af99f6588188fac8fb09c8` 无差异。检查共享候选未发现匹配上述输入的清单，旧 `f7377eb` 结果保留，不能作为本次修复后通过证据。

- `python -B scripts/verify-virtual-camera-2d.py --preflight --output G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35`：退出码 0；`run-8902a348b3a8/receipt.json` SHA-256 `aec96f02cb252a9cc5b2cf8f7e677c2fe5580ae348f447f4e3db513f693d6e3f`。
- `crew-build -- powershell -NoProfile -ExecutionPolicy Bypass -File G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/freeze-f0c138e.ps1`：冻结脚本在计算锁文件哈希时因 Windows PowerShell 无 `Get-FileHash` 退出，未开始构建。
- 改用 `crew-build -- pwsh -NoProfile -File G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/freeze-f0c138e.ps1` 后受管队列长时间排队，尚未开始构建，本次停止排队。未产出 `f0c138e/candidate.json` 或新双端指纹。
- 待补交：冻结匹配候选；执行正式 VC-01～05、CS-01/03/05/06 并登记逐项退出码、像素、输入及 Inspector 原图；通过后交同候选与证据给 task_fba18cd8。本轮无修复后双端运行结果，不能判定通过或失败。

### 本轮续验（2026-12-04）

- 集成提交 `d703df5aae7e05babfa952c47e8a08500e8c3816` 已包含修复 `82cedb56bd6f0b8c9cfaf78bf4c67a9e1267f980`，并合入当时的 `rewrite/v2` `2c74c87deb260b8a4d72bda22036146550ceb2f5`。共享候选目录逐个比较 `crates`、`assets`、`.cargo`、Cargo 清单与锁文件、`third_party` 和正式驱动，未发现匹配候选。
- `python -B scripts/verify-virtual-camera-2d.py --preflight --output G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35`：退出 0；回执 `run-1e591efbe15a/receipt.json`，SHA-256 `aec96f02cb252a9cc5b2cf8f7e677c2fe5580ae348f447f4e3db513f693d6e3f`。
- `crew-build -- pwsh -NoProfile -File G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/freeze-d703df5.ps1`：受管队列等待超过四分钟，未进入编译，人工终止排队，进程退出 1；不是编译失败。未产生候选清单或双端指纹。此前 `9223c99` 构建也在等待时终止，原因是主干新增资产。
- 本轮 VC-01～05 和 CS-01／03／05／06 均未执行，不能推断通过；原 `f7377eb` 的 VC-02／03 与相机栈结果、失败细节及证据保持上文记录。Inspector 原图与输入记录尚未在新候选生成，未交 task_fba18cd8。
- 续跑：核对最新主干与共享候选；无匹配时在干净集成提交上按 `freeze-d703df5.ps1` 模板更新预期 SHA、目录及构建日志名后，运行受管冻结命令。冻结成功后执行上文正式 VC 驱动及相机栈回归，逐项登记实际退出码、双端指纹、原图与输入记录。

## 共享候选复验（2026-12-04，c85ba26）

- 本工作树 `f094953ee55b23dcf56c04d1979e841da069f8d7` 的 crates、assets、Cargo 配置及锁文件、third_party、正式驱动与远端主干 `c85ba264d8d3ca360a6eb38182b25df5a13e24cd` 相同，包含修复 `82cedb5`。复用 task_6f6a3e21 在途受管构建，未重复编译：`cargo build --locked --offline --release --message-format=short --manifest-path Cargo.toml -p me-editor -p me-player -p me-cli`，退出 0，日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/cargo-release.log`。
- 原共享清单 `G:/work/github/MEgine/tmp/shared-release-candidates/c85ba26/candidate.json` SHA-256 `3bb1eb72e38516572687ae727e58102f4eb3ed3292028d196df8038f1ed7761e`；Editor `0157b47038726563fc96fb051afcd9343c172110a2c47a1480063b594fbd6a49`；Player `96bd744cacaacfc99f028c458ff5d4e4d627a56b055004381bdb8d26964d0775`；目标 `x86_64-pc-windows-msvc`、Release。
- 原清单格式缺少两个验收驱动要求的 `build_exit`、`source_after` 等字段，直接运行 VC 和 CS 驱动均退出 1（`KeyError: build_exit`），未启动宿主。兼容清单 `G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/c85ba26-compatible-candidate.json` SHA-256 `219408a22d0283f68d9ee12795bcfa8361cadc107912f18fc75bd91455fb71d5`，从原清单映射退出码及配置；`source_after` 是检查生产工作树当前干净、HEAD 为清单的 workspace_commit 后重建的，并非构建结束时采集的快照，不能证明构建全过程无瞬时源码改动。未修改共享清单或二进制。
- 预检 `python -B scripts/verify-virtual-camera-2d.py --preflight --output G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35` 退出 0，回执 `run-bb6f15e57309/receipt.json` SHA-256 `aec96f02cb252a9cc5b2cf8f7e677c2fe5580ae348f447f4e3db513f693d6e3f`。
- 正式复验：`python -B scripts/verify-virtual-camera-2d.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/c85ba26/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/c85ba26/me-player.exe --candidate G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/c85ba26-compatible-candidate.json --output G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35` 退出 0；21 场景、40 次宿主运行均退出 0，回执 `run-92aed5bc7f09/receipt.json` SHA-256 `3a48c0b88cd37024cfe891d3ee2d8c9cee2a25fbe9224ccb3c3c841581ebf64b`。
- VC-01 通过：选举、生命周期、ECS 槽位复用和代次、Base 失效恢复；VC-02 通过：逐帧步进、切换打断、暂停与单步；VC-03 通过：双端位姿、半高、两档投影和实际像素；VC-04 通过：Overlay 合成、Canvas 点击归属、世界捕获及零尺寸；VC-05 通过：Inspector 输入、Undo/Redo、旧档、RON／二进制往返及离屏尺寸。每项细分帧与宿主退出码见上述回执。
- 相机栈命令 `python G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/replay-camera-stack-cs.py --candidate G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/c85ba26-compatible-candidate.json --output G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35` 退出 1：CS-03 6/6、CS-05 12/12、CS-06 12/12；CS-01 的 16 个宿主退出 0，但汇总器读取旧基线不存在的 `snapshots` 字段失败。`python -B G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/audit-cs01-c85ba26.py` 退出 0，独立复核 CS-01 16/16，整图最大 RGBA 差 0；`cs-regression-09ceadbe/cs01-audit.json` SHA-256 `ca33369046010677374d690e02026646f724b4012dc423d803543437d2227750`。汇总器缺陷仍待修。
- task_fba18cd8 可复用上述同一候选；Inspector 原图目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/run-92aed5bc7f09/VC-05-editor/editor/`，输入 `run-92aed5bc7f09/fixtures/VC-05-editor.json` SHA-256 `be05acb5ba675377a04bfa95562160555a87b85792c9b3958c64fe62e9b1520b`。因清单格式／构建后快照缺口及 CS 汇总器退出 1，保留上述限制供统筹审定。
