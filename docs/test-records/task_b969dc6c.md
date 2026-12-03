# task_b969dc6c · RectMask2D Softness MS-04 Release Editor 定向复验

透视 Scene 后代选择、正交 Scene 遮罩选择与 Editor Game 回放通过。透视 Scene 遮罩本体选择的 Release 原帧尚缺。

## 候选与路径

复验前后集成主干 origin/rewrite/v2 均为 `70afc83a0f4690455cce65d78c4660de27704223`，包含 `bdc481d24b8c4460185ef7344def4c637b15d430`。共享目录无匹配候选，使用共享 target/ 增量构建一次 Windows x64 MSVC Release Editor。提交只包含本记录。验收依据为 [技术规格 §4～5](../designs/canvas-rect-mask-softness.md#4-共用双端真值)及[上游离屏验证](task_31864d3a.md)。

下文路径以主工作区 G:/work/github/MEgine 为基准。`$root` 为 tmp/docs-artifacts/canvas-rect-mask-softness，`$out` 为其下 task_b969dc6c/release-70afc83，`$freeze` 为 tmp/shared-release-candidates/70afc83。

| 文件 | SHA-256 |
| --- | --- |
| $freeze/candidate.json | 658e0a155a584166f050c9961abadc4364db1f441af242c6d671b7b253493fb2 |
| $freeze/me-editor.exe | 527ac56fee54f8245beaf768947aaba98e98c7bf0c38d0f1d0aad4e3cfbbc7fb |
| Cargo.lock | f1fb6359d1d5cb4cdab41ee90ee44503d601c63fbef9291640d0a1a03de49801 |
| Cargo.toml | a4f7a6d79dbdc1f113e97ebab29dcfe0402ba95816ac249619cb5ce9cfeab574 |
| assets/canvas-rect-mask-softness/manifest.json | 7a8845899412af413643f95b3af9d5ad4990dea1e5c94992a60cad3cf5e1a913 |
| $root/ui-walkthrough/task_550ddb1f/perspective-selection.mscene.ron | d3c1fd6c23afa7601ef6bdf021a3cef027a0d715186a107d478809c987896ee2 |
| $out/ms04-project/manifest.json | 3391e942aca069670a8a263f90cc72841bf6bf0834d277c155e6c5f0351b920c |
| $out/preflight.json | f3f630c1c37160de4ffefafad4bc7121bcb6191f061609a140cff7f03448d95c |

## 命令与实际结果

从任务工作树执行，传入绝对路径。$editor 指冻结的 me-editor.exe。宿主原始命令及退出码见 $out/replay-exits.json。

~~~powershell
cargo build --locked --offline --release -p me-editor --bin me-editor --message-format=short
& $editor --engine-info
crew-build -- python -B "$out/stage-ms04.py" $root
python -B "$out/preflight.py" $root
& "$out/replay.ps1" -Editor $editor -Root $root
python -B "$out/scene-audit.py" $root
python -B "$out/game-audit.py" $root
~~~

七条命令与三个离屏宿主调用均退出 0。构建日志和其余退出码保存在 $out/build.log 及 $out/*.exit。构建报告 polygon_vertices.rs:61 的未使用字段警告。

| 复验项 | 结果 |
| --- | --- |
| 夹具与历史指纹 | 93 项旧矩阵输入、60 项本次 MS-04 输入、旧候选双端二进制与五项历史交接证据复核通过。 |
| 透视 Scene，选中后代 PerspectiveSelection | 880×640，DPI 1。硬边 x=270／511，内偏点线 x=337／477，点距 4 px，线长 152／120 px，与同一透视投影一致。两侧渐变带色差向内递减，带外抽样差为 0。原帧显示 `RectMask · Hard edge · X Left/Right 8.0 px`，对应 Canvas 逻辑宽度 [8,0]。 |
| 正交 Scene，选中遮罩 RectMask | 相同图例，与原正交帧最大 RGBA 通道差 0，PNG 字节一致。 |
| Editor Game | 23 例、116 帧、324 个取样通过。Overlay、Camera、正交 WorldSpace、Overlay 2× 和透视 WorldSpace 均通过像素及命中判定。116 帧与 73058df Editor 最大 RGBA 通道差 0。透视 (167,89)、(159,89)、(179,89) 的 RGB 为 184／0／255，Alpha 均为 255，子按钮点击增量 1／0／1。 |
| 透视 Scene，选中遮罩本体 | Release 抓帧覆盖缺口。复现为 replay-exits.json 的 perspective-RectMask 条目。--select RectMask 经 scene_document.rs 的 select_entity 与 canvas_ops.rs 的 set_rect_tool(true) 自动切入正交。现有抓帧入口需要补上选中后切回透视再抓帧的操作。上游测试 perspective_scene_draws_guides_for_mask_and_descendant_without_rect 已分别断言两种选择的硬边、内偏线、渐变带及逻辑像素标注。该断言和修复文件相对 bdc481d 无差异。 |

上游定向 Rust 测试因两个粒子 Inspector 夹具报 E0308，首跑退出 1。暂补布尔项后四项通过，随后还原。两份测试源相对 bdc481d 一致，本轮未重复该命令。三条 Release 宿主命令已实际运行。

| $out 下的原帧与报告 | SHA-256 |
| --- | --- |
| perspective-PerspectiveSelection.png | b549b57587548d2e1718e98534e905b3074eef8d1b437e8c8c0e87fa50494b5c |
| perspective-RectMask.png | f839176b8da281966a82f1bbd8ca2b1f0b3d271c6953d359d94e18796514c678 |
| scene-audit.json | 09446d3ff74355c33eb5d803d4621b41e9ea956b1a4e87c111b5e7f613ba136d |
| game-audit.json | fcfdb659f4126a8b945f33556a21625a3fad4b931395ab84fe895dd692a787b2 |
| ms04-game/frames.json，原帧位于同级用例子目录 | 43021252f783d176e491d147b62b7d9561483ea3456dd43feda5a24eb65cb62a |
| handoff-task_550ddb1f.json | e78fbd205eb027fbd76975ec1b6504bedd6954ad8d12f44e2fbacea2bad98a06 |

## 历史回执与交接

[task_65ec9988](task_65ec9988.md) 的 MS-01～06 双端矩阵、MS-06 作者回放、正交精确右边界及 Canvas 回归保留为 73058df 的实测证据。Player 路径为 tmp/shared-release-candidates/73058df/me-player.exe，SHA-256 为 80c17ef19eb059bccc1255f678c0e039337bb1c4bc32432af9c4c5374eb52131。候选清单 SHA-256 为 0a9d4401185f602ad17a14e55c9ee77f4f946fa39a82d48d1007aa10234835e6。

两提交间的依赖清单、锁文件、遮罩夹具和 Canvas 校验脚本一致。MS-04 修复限于 Editor Scene。其余集成差异含 Android 适配器、共享 GPU 日志、GLES 全屏三角形的等价取点和粒子回放路径。MS-04 夹具关闭 Pixel Perfect。本轮的 116 帧 Editor Game 对比验证了相关行为。Player 沿用旧候选证据，70afc83 Player 未在本轮构建或运行。

task_550ddb1f 使用 $out/handoff-task_550ddb1f.json 所指的同一冻结 Editor、两张 Scene 原帧和 Game 原帧索引。透视下直接选中遮罩本体的 Release 抓帧需补证。

## 补验 · 复用 Release 候选及重跑定向测试

复验开始时集成主干为 1ec40c5ac671f4a382fce4337f896220940ff491，结束核对推进至 64f1cde3b9083f72240e9759e9064bd6d65b021b，期间只新增 docs/test-records/task_eeebe6b2.md。1ec40c5 与冻结提交 70afc83 的差异为两份粒子 Inspector 测试的 folds 初始化及 docs/test-records/task_48ce7ef8.md。锁文件、目标配置、Release 源码与遮罩夹具一致，复用原候选并核对清单及二进制指纹。

补验原始产物在 $root/task_b969dc6c/follow-up-1ec40c5，下面以 $follow 表示。使用原命令的同一夹具与审计逻辑。此轮夹具抽取直接运行 Python，只复制输入并生成清单。

~~~powershell
python -B "$follow/stage-ms04.py" $root
& "$follow/replay.ps1" -Editor $editor -Root $root
python -B "$follow/scene-audit.py" $root
python -B "$follow/game-audit.py" $root
cargo test --locked --offline -p me-editor --bin me-editor -q canvas_clip_gizmos::softness::tests
& "$follow/camera-replay.ps1" -Editor $editor -Out $follow
~~~

- 夹具抽取、三条 Release 宿主命令和两条审计均退出 0。两张 Scene 原帧、Game 帧索引和夹具清单与首轮逐字节一致。Scene 正交差及 Game 的 116 帧最大 RGBA 通道差均为 0，透视三点 184／0／255，子按钮点击增量 1／0／1。宿主完整命令在 replay-exits.json，SHA-256 38497f05b7866c45d14a5daa2beb7f3d5720cc390999cf2f1a83aee1b58f1622。game-audit.json 的 SHA-256 为 484248a437f559f3a3b4113289c35b5d197825d2bf1fecfc8e9e75becec6c973。
- 定向 Rust 测试在任务工作树 7ecd6a6 退出 0，4 通过、0 失败、305 过滤。此前阻塞 Rust 测试的两个 E0308 已修复。四项实测含 WorldSpace 透视下同时覆盖遮罩本体和无 RectTransform 后代的图例测试。mask-unit.log 的 SHA-256 为 528cc0f3caf1cf8bf0cad429de53858ebdf45ab76dbf5b5bfedf344f56cbf48d。
- 追加在 Camera Canvas 根节点挂遮罩的候选抓帧。两条宿主命令均退出 0，但直接选择遮罩仍切换为正交。场景加载按 UiCanvas 的组件依赖补齐 RectTransform，进入 2D Rect Tool，另一张基准帧在选择非遮罩实体时保留透视。遮罩本体透视可由定向测试自动验证，冻结 Release 的本体透视原帧仍需可在选中后切回 3D 的离屏抓帧入口。camera-exits.json 保存实际复现命令和退出码。补充夹具 camera-canvas-mask.mscene.ron 的 SHA-256 为 4bd2f4bc231e6f3a91d6f77f77df274d383decc4edce45e08df974dc03848d77。失败形态原帧 camera-RectMask.png 的 SHA-256 为 386352b781f2150e6fa9173b7d9ebb3116a51a6bf4f42b864e0d1815905f0a3a。

下游 task_550ddb1f 的补验交接清单为跟进目录下的 handoff-task_550ddb1f.json，SHA-256 为 9fc80185b54e387f239ce20afc82f22e53f5f2b78d00008719aa8be1a18eb888。
