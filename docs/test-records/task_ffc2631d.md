# Inspector 通用控件整改前后复验

`task_ffc2631d`｜**验收失败**。用 IN-Q 冻结候选原件重跑六个离屏抓帧和两项回放，八个入口均因主线程栈溢出退出。INS-01～07 的候选验证均失败于启动门禁，整改后的控件数值与视觉状态未测得。

## 输入和证据

- 交付文件为 `docs/test-records/task_ffc2631d.md`。规格为 `docs/designs/inspector-shared-controls.md`。IN-Q 回执为 `docs/test-records/task_b5efec40.md`。
- IN-U 基线 `c3a8a1b5778f799cfa8e289461358f918bc56848`，Editor SHA-256 `c9b5b9b50385339d677507963fd64475b25f21f79b97b3d32bc1f2e8190cd8b9`。基线原图 14/14 指纹匹配，基线 Editor 的 `--nographics --engine-info` 退出 `0`。抽查两张窄栏预览，确认 Transform 默认轴值不可见，Sprite 两个排序标签截断。
- IN-Q 候选 `4dbf631a9a5afe836a0b227f6a5bfc8f9853eb14`，构建源码 `744faf0b0a1598d2646b2317bc717a4449aa669c`，Windows x86_64 MSVC Release，默认特性。`tmp/shared-release-candidates/4dbf631/me-editor.exe` 实算 SHA-256 `ddd72f75960b16ef01be73a3a321a438e87e215dfe4317e4d12a34fa96d9e195`，与同目录 `candidate.json` 一致。
- 抓帧与回放从任务源码 `acced75b54100d6d82c215f2ae436ad998294a4e` 执行，两份场景夹具相对 IN-Q SHA 无差异。复验期间远端 `rewrite/v2` 推进到 `024f77b794033ebf17b6c2ffd0afa6ea1af5cefd`，新增的是 2D CPU 粒子速度限制任务，仍无此次 Inspector 修复单及对应冻结 Release 候选。核对见 `candidate-availability.json`。
- 实测证据位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_ffc2631d/`。`baseline-verification.json` SHA-256 `273ec4a4a64dbff7b4e763dee0715e7de73b26d5e3070e5660b80176a8f65338`，`replay.json` SHA-256 `5684e4a55c93d3ad4c13b9dc25cbb115ae75f2e7c64ec7b4eabed80ecb4b3e1d`，含逐入口参数、退出码和日志指纹。原始基线在同级 `task_42fa76f2/`，以下证据路径相对于这两个目录。

## 逐项判定

前值来自已核验的基线。宽度顺序为常规 368 px、窄栏 200 px。粒子交互回放使用 358／200 px 内容区，Prefab 回放使用自己的 360／200 px 测试布局。

| 编号 | 基线测量或行为 | 候选判定及后值 | 复现与涉及控件 |
| --- | --- | --- | --- |
| INS-01 | 368 px 行高 24 px，行距 5 px，Scale Y/Z 起列左移 10/18 px。200 px Position 边线直段 9/8/9 px，数字不可见。`transform-{368,200}.png`、`capture-measurements.json`。 | **失败**。两次抓帧均崩溃，后值缺失。`transform-{368,200}.log.stderr`。 | 选 `HeroSphere`，测 XYZ 矩形、内边距、间距和锁槽，再点三个轴中心。涉及 `prop_row`、`vec3_row`、数值框和等比锁。 |
| INS-02 | 368 px 输入起列距外栏左 126 px，相邻字段顶边差 29 px。200 px 的 Sorting Layer 和 Order in Layer 截断，Order 边线直段由 156 降至 39 px。`sprite-{368,200}.png`、`capture-measurements.json`。 | **失败**。两次抓帧均崩溃，后值缺失。`sprite-{368,200}.log.stderr`。 | 选 `GemWest_FlipX`，量排序标签、Order 输入及增减和 Locate 命中区。涉及 `prop_row`、`field_box` 和 `picker_field`。 |
| INS-03 | 三样本均有展开态基线，粒子组件头在 200 px 显示 `Particle Syste…`。粒子 Appearance 的 Color Curve 在两档可打开并双向遍历。`particles-200.png`、`particle-replay/summary.json`。 | **失败**。三个样本抓帧和粒子回放均崩溃，标题显示、热区与焦点回退未测。`replay.json`。 | 聚焦子项后点击组件头折叠，检查子项移出命中和 Tab 顺序、焦点回到标题。用 Enter/Space 展开并检查首项可达、勾选和菜单热区独立。涉及 `component_header`、`component_header_checkable` 和模块折叠头。 |
| INS-04 | 两档 Loop 与 Prewarm 边线顶边差 29 px，绘制高度 16 px。Prewarm 可用／禁用的 22×20 px 取样区分别差 0/0 像素。基线粒子回放有 3 项 Prewarm 联合断言失败。`prewarm-capture-measurements.json`、`particle-replay/summary.json`。 | **失败**。粒子抓帧和回放崩溃，禁用样式、命中和历史后值缺失。`particles-{368,200}.log.stderr`、`particle-replay.log.stderr`。 | 在 `MainEmitter` 保持 Prewarm 勾选，分别关闭 Loop、开启 Trigger Only。检查提示、热区、点击／Space／Tab 跳过以及历史差量。涉及共享复选框、属性行和依赖提示。 |
| INS-05 | Burst Time／Count 在 358 px 同排、各 99×24 px，提示 1 行。在 200 px 上下排列、各 103×24 px、间距 5 px，提示 2 行。两档溢出和无效提交历史增量均为 0。`particle-replay/summary.json`。 | **失败**。粒子回放崩溃，提示布局、草稿和焦点后值缺失。`particle-replay.log.stderr`。 | Burst Time 输入 `999` 后 Enter，检查草稿与错误提示，按 Escape 后双向 Tab，再提交有效值并查历史。涉及字段组、错误消息行和数值草稿。 |
| INS-06 | 缺图选择器红色边线直段 167/47 px。停用前后两档的 Sprite、Color 和排序输入边线同位。`sprite-{missing,disabled}-{368,200}.png`、`capture-measurements.json`。 | **失败**。Sprite 抓帧入口崩溃，缺图纠正、可读提示及停用后的焦点路线未测。`sprite-{368,200}.log.stderr`。 | 复用 IN-U 两个 Sprite 场景副本，检查缺图提示和完整文件名，重新选择或清空，再在 Enabled 关时编辑 Order。涉及对象选择器、错误消息和组件开关。 |
| INS-07 | 普通实体对照在 360／200 px 的 Position X 命中区为 70×24／17×24 px，有效 Enter 增 1 条 Undo。基线源码检查显示非法确认先清焦点，`HeroSphere` 与 Sprite 的非法状态没有现场测量。`transform-positive-control/summary.json`。 | **失败**。Transform、Sprite 抓帧和 Prefab 回放均崩溃，焦点轮廓、草稿、提交值与历史后值缺失。`replay.json`。 | 两档对 `HeroSphere` Position X 输入 `-`，对 `GemWest_FlipX` Order 输入 `999999999999`。检查 Enter、Escape、双向 Tab、滚入可见区和有效提交的 Undo 差量。涉及数值框、键盘遍历和提交校验。 |

## 执行记录与复现

从仓库根目录执行。静态抓帧使用 Default 布局、DPI 1.0、`1600×900`／`873×900`。脚本遇到首错停止，本次按 `replay.json` 的 `runs[].arguments` 拆开执行，取得八个独立退出码。标准错误均为 `thread 'main' … has overflowed its stack`，退出 `-1073741571`（`0xC00000FD`）。同一候选的 `--nographics --engine-info` 也复现相同错误。

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/4dbf631/me-editor.exe'
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_ffc2631d'
& $editor --nographics --capture-editor "$out/transform-368.png" --width 1600 --height 900 --dpi-scale 1 --layout default --select HeroSphere
& $editor --nographics --capture-editor "$out/sprite-200.png" --width 873 --height 900 --dpi-scale 1 --layout default --select GemWest_FlipX --mscene assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron
& $editor --nographics --capture-editor "$out/particles-200.png" --width 873 --height 900 --dpi-scale 1 --layout default --select MainEmitter --mscene assets/particles-2d/scenes/Main.mscene.ron
& $editor --nographics --verify-particles-2d-narrow "$out/particle-replay"
& $editor --nographics --verify-prefab-overrides "$out/prefab-positive-control"
cargo test --locked -q -p me-editor --bin me-editor inspector_shared_controls -- --nocapture
```

本次定向测试在受管队列等待约 6 分钟后取消。主干已前进且修复单尚未合入，编译和用例均未开始，队列命令退出 `-1`。证据为 `shared-controls-test.log` 与 `shared-controls-test.exit`，日志 SHA-256 `2c121be089c858d14d37a183375e135ad6d40b6cbc67dcd4fa762abe836c7733`。IN-Q 原单退出 `101`，当时 `me-audio` 未解析 `MixerCompressorDef` 及 `compressor` 字段。

## 修复后复验范围

共享验证单先复用与合入修复 SHA 匹配的未修改冻结候选。缺少候选时，用共享 target 统一构建一次 Windows x86_64 MSVC Release 默认特性 Editor，归档 `candidate.json` 和二进制 SHA-256。运行 `scripts/replay-inspector-shared-controls.ps1` 的六个抓帧和粒子／Prefab 回放，再执行定向测试。另抓取关键焦点、禁用和错误状态，按 INS 逐项补布局树矩形、像素和交互指标。

IN-Q 扩栈诊断曾在 Prefab `PF-10.geometry_keyboard` 和 `PF-10` 失败于 `Scale axis width below 58 px`。修复候选需复测这条独立的 Prefab 门禁，位置 `crates/me-editor/src/headless_prefab_overrides/inspector.rs:94`。普通 Transform 的 INS-01 门禁为每轴至少 54 px。
