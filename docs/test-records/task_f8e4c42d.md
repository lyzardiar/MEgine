# task_f8e4c42d · 3D CPU 粒子深度广告牌与 Player 离屏入口

规格见 [3D CPU 粒子 §3、§5](../designs/particles-3d-cpu-billboard.md)。父分支集成点 `e51d162` 已包含固定步、归档和 Cook 候选 `b982230`，以及渲染 `e235b7b`、Player `57cdff3`、共用夹具 `aea7d27` 和两份子单补充回执。

## 实现与接入

- `crates/me-render/src/particle_3d_frame.rs` 从只读模拟快照构建 `ParticleDrawFrame3D`。`ExtractedScene::particle_draws_3d` 接受 Editor Game、Scene 独立预览和 Player 的各自会话。每相机沿自身 Right／Up 展开并裁切，按中心深度由远到近统一排序，同深度使用层级先序及出生序号，仅合批相邻的同纹理、采样及混合状态。
- `crates/me-render/src/particle_3d_frame/gpu.rs`、`passes/geometry.rs`、`pbr_pipeline/urp.rs` 和 `shaders/particle_3d.wgsl` 在透明网格后、后处理前绘制线性 HDR 粒子。读取不透明及 Alpha Cutout 深度，允许等深并关闭深度写入。空绘制保持原帧事件。纹理查询和后续合成的接线详见 [渲染回执](subtask_5827b1f5.md)。
- `crates/me-player/src/{args,main,presentation,headless_capture,particles_3d_report}.rs` 共用窗口及离屏绘制准备，并支持 `--headless-capture [PNG] --frames N --particles-3d-report <JSON>`。报告从 F0 按实际固定步采样，按持久场景 ID 排列发射器，附相机、实际种子、粒子状态和适配器。合流修正了 `presentation.rs` 与 `headless_capture.rs` 的相机统计，采用实际目标尺寸的有效视口投影及共享裁切规则。字段映射见 [Player 回执](subtask_7d515adf.md)。
- `assets/particles-3d/` 提供 6 个可 Cook 场景与 11 对资产及侧车。固定步、世界轨迹、24 个四象限采样点、16 个深度／混合探针及 P3D-06 的前置基线记录在 `README.md`、`contract.json`。基线提交为 `a5086ad4a96576643dbb2a26ce3b2b9d8c6d12e3`。

## 合流后定向验证

| 命令 | 退出码与结果 |
| --- | --- |
| `cargo test -q -p me-render --lib particle_3d -- --nocapture` | 0，5 项通过。覆盖透视、正交、90° Roll、近面、跨纹理／混合稳定排序、部分遮挡、等深、两种混合公式与附件深度、默认空和零 Alpha／边长的像素与 Frame Debugger 事件。 |
| `cargo test -q -p me-player --bin me-player --test particles_3d_report -- particles_3d_report --nocapture` | 0，CLI 单测和原生 Player 离屏集成各 1 项通过。F0–F7、出生序号 0／1／4、诊断、视锥外及零值存活而跳绘通过。F4 开关报告的 PNG 字节完全一致。 |
| `crew-build -- python -B tmp/docs-artifacts/task_f8e4c42d/check_player_fixture.py G:/work/github/MEgine/target/debug/me-player.exe` | 0，6 次 Player 退出码均为 0。FixedStep F0–F8 计数一致，跨轮循环首次在 F4 出生。WorldSpace 的 8 个中心、线性颜色及边长样点最大绝对误差为 `1e-7`，零尺寸／Alpha 保留存活且跳绘。三种相机 F2 的粒子状态相同，各提交 2 粒。DepthBlend F2 存活并提交 20 粒，含深度遮挡。 |
| `python -B tmp/docs-artifacts/task_f8e4c42d/check_billboard_png.py` | 0，三种相机最终 PNG 的 24 个四象限和 3 个附加 RGB 探针通过。线性 HDR 数值和深度使用渲染定向用例判定。 |
| `npm run check:asset-meta` | 0，86 个适用资产，缺失、未跟踪和错误均为 0。另直接核对夹具 11 对资产与侧车。 |
| `git diff --check`、`git diff --cached --check` | 0。 |

适配器 AMD Radeon RX 6800 XT，Vulkan，AMD 专有驱动 26.11.2。渲染探针 `Rgba16Float` → `Rgba8UnormSrgb`，最大通道误差 `1/255`。Player 离屏格式 `Rgba8UnormSrgb`。

原始证据位于 `tmp/docs-artifacts/task_f8e4c42d/`。日志 SHA-256 为 `render.log` 的 `bc5e73fcb0e21e90eb643c2899c5bcd08ebd5d033943b62c7a0561073b49abdb`、`player.log` 的 `e5335783092426284c2f5b45e2dfb0c8ae73d8f277f4bc03ed8fb3d3d465ad8c`。

夹具实测日志 `fixture.log` SHA-256 为 `9d5b6e3c6e2589d415d1b8e5f4524e2804713885283d053209f5e1ab753d833f`，内含 6 个场景输入的 SHA-256。Debug Player SHA-256 为 `775d232a53daa72cb72b268f64a92934953eb00daa5380dbcd9d3ba63242239b`，`contract.json` SHA-256 为 `154dabe3eaf47f0784b3c26e0187e9ea7f1c87352ffa97c35685129b19db81bc`。每次使用夹具副本，实际调用如下。按定向验证表中的场景和固定步替换示例参数。

```powershell
$dir = 'tmp/docs-artifacts/task_f8e4c42d'
& 'G:/work/github/MEgine/target/debug/me-player.exe' --project "$dir/fixture" --scene assets/scenes/WorldSpace.mscene.ron --width 384 --height 256 --frames 7 --headless-capture "$dir/WorldSpace-f7.png" --particles-3d-report "$dir/WorldSpace-f7.json"
```

## 待批次验证

`task_7f6f6a1a` 从共享 Release 冻结候选执行生产 Cook、Editor／Player 的逐步与每相机提交数终验，以及同适配器的最终图像与 HDR 探针双端对账。P3D-06 本次定向检查通过同候选空路径／帧事件对照，功能前和候选的双端全图逐像素比较留待该批。夹具子单的源项目 Cook 回执见 [夹具验证记录](subtask_d2396a5b.md)。
