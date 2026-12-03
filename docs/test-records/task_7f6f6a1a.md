# task_7f6f6a1a · 3D CPU 粒子 Release 批次验收

依据 [3D CPU 粒子规格 §5](../designs/particles-3d-cpu-billboard.md#5-共用验收与冻结候选) 和 `assets/particles-3d/contract.json`。本单仅更新本记录，业务源码和验收夹具未改动。

## 冻结候选

- 远端 `rewrite/v2` 和本工作树在构建时均为 `9f338fea88f18520c13092c9d43c9f2fcd86aa80`，包含单面 Quad 修订 `df78e2c`。源码树 `1c624f9b267fdf7d5f8326bdc653203febb7132e`，`Cargo.lock` SHA-256 `c71a8f58819b61df03a353ab898a53b3e68bd6253bb62f9e27e40866d8d34fb1`。
- 共享目录根为 `G:/work/github/MEgine`。下文 `C` 为 `tmp/shared-release-candidates/9f338fe`，`E` 为 `tmp/docs-artifacts/task_7f6f6a1a/9f338fe`。没有同一提交或源码树的现成冻结候选。已核对 `a0bd5b8` 的源码树和锁文件均有差异。
- 在托管工作树通过 PATH 中的受管 Cargo 执行 `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli`，退出 0，用时 10 分 37 秒。Windows x64 MSVC Release，rustc 1.100.1，继承共享 `G:/work/github/MEgine/target`。日志 `E/build-release.log` 的 SHA-256 为 `54f1b49187b66613b8d35b453607865e24f32b57ab1b4beeb725b5b2ca02a715`。

| 路径 | SHA-256 |
| --- | --- |
| `C/candidate.json` | `b37f731503bb4358d11dd20a87b9f4735179acafdc16c3e5a0f9f2a5f5f51a87` |
| `C/me-editor.exe` | `b48a4f7457bc9a772b0b2bdd2a69ad620c255c834a17d4dc9e789bb9686c0529` |
| `C/me-player.exe` | `0f84cd9b759d3c125ebb44cde67a5edd77222ae18b80b69ba8807abf81f506cb` |
| `C/me-cli.exe` | `9e7d149ee5aef71bb46c5d7d3968eb5eec7808a67aea8970d22447a1981458ba` |

## 已执行

使用 Vulkan / AMD Radeon RX 6800 XT，vendor 4098、device 29631，AMD 专有驱动 26.11.2。3D 粒子夹具固定步 1/60 秒，Game 与 Player 目标为 384×256 `Rgba8UnormSrgb`。

| 验证 | 实际命令、退出码及证据 |
| --- | --- |
| P3D-01～03 Editor | `C/me-editor.exe --nographics --verify-particles-3d tmp/docs-artifacts/task_7f6f6a1a/9f338fe/editor`，退出 0，Game 6/6。首跑传入共享目录绝对路径，因无头入口要求输出位于当前工作树的 `tmp/docs-artifacts/` 而退出 1。用工作树内路径重跑，发布报告与帧到 `E/editor/`。首跑日志 `E/editor-first.log`。 |
| P3D-04 作者事务与预览 | 同一正式 Editor 门禁 5/5，退出 0。覆盖添加、字段编辑、撤销重做、RON／二进制往返、播放与步进、Scrub 请求替换、宽窄栏、2D／3D 播控选择和 Scene／Game 池隔离。 |
| P3D-04 生产 Cook 及归档回读 | `crew-build -- C/me-cli.exe cook <工作树内证据目录>/editor/project --clean`、`crew-build -- C/me-cli.exe build <工作树内证据目录>/editor/project --target windows --out E/package`、`C/me-editor.exe --nographics --verify-particles-3d <工作树内证据目录>/editor --cooked-authoring E/package`，均退出 0。Cook 处理 3 张纹理，Windows 包的 Player SHA-256 与冻结 Player 一致。Editor 确认作者 RON 与生产二进制全部字段一致，核对 Sprite 区域和源字节。 |
| P3D-01～03 Player | `C/me-player.exe --project E/package --scene assets/scenes/<场景>.mscene.bin --width 384 --height 256 --frames <F> --headless-capture <PNG> --particles-3d-report <JSON>`。FixedStep F8、WorldSpace F7、三相机各 F2、DepthBlend F0／F2，7 次均退出 0。相机和 DepthBlend 另附 `--frame-debug-capture <DIR> --replay-step <F> --no-gpu-timestamps`。 |
| P3D-06 Player 像素 | 复用首次合入 3D 粒子内核前的候选 `7355b4abb6f7e4d48caa8962a43c1716474f33a6`。按规格参考提交 `a5086ad4` 核验三个场景 blob，两候选采集同一夹具副本。历史与新候选各 6 次 Player 离屏调用均退出 0，2D Main F0/F1/F3、2D Blend F1、3D Main F0/F60 的整帧 RGBA8 每通道最大差皆为 0，变化像素皆为 0。 |

| 证据（相对 E） | SHA-256 |
| --- | --- |
| `author-cook-runs.json` | `4e2c0c8a72dc97105817f4138f5c5878763e67ca7a86e9fc543d6a53c15c4ae0` |
| `editor/p3d-04.json` | `6c7bb7852582cb9849aef716376a52a705105ff8ae4311a9423a90e19e373eea` |
| `editor/p3d-04-cook.json` | `8172c955be379deeedcfc4907d3e4f726c81fdc0daa2f062c12649775fe3b271` |
| `package/assets/scenes/EditorAuthoring.mscene.bin` | `b17f0aa15389bf5b33c984a99db204189fd8c47614781814375f530060a9aaf3` |
| `player/runs.json` | `cef87e0a2f316dee7a54724477ef937fcd5be429d77ec231b6774743e2dff7d4` |
| `p3d-06/history-player/runs.json` | `5b2af6ffaa27618f5eab2c1afb284868b95db93ea23e3123bc9fc836a101e5b5` |
| `p3d-06/candidate-player/pixel-diff.json` | `09c14813705592f55f7ccc44296a66bdddac2162b6ef5902c873551c39d47b68` |

历史候选清单 `tmp/shared-release-candidates/7355b4a/candidate.json` SHA-256 为 `91eabd02d2cf4da1d320cfef3a9b54b39e52e6b837016db3f707042f23577a6b`；实算 Editor 和 Player SHA-256 分别为 `6e7ba056f055eda8308a975e69839aebf45431701ba7b7a39d1b99956686ea7a` 和 `844dc78d7ea8211e46a80703a499001deb60f089fd4738064b5587a4817a3d35`。

## 批次判定

复核时远端主干为 `9ccaab2a822bc95197b9feb608b4a49fb1f2cec6`。执行 `git diff --name-only 9f338fe 9ccaab2 -- . ':!docs'`，变更集中在 `crates/me-editor/src/headless_canvas/tilemap/topologies.rs`、同名目录内的 `tall_brush.rs` 和 `ui.rs`、以及 `crates/me-editor/src/tile_brush_toolbar.rs`。粒子源码、夹具和锁文件无变化。较新的 `00aa3f8` 清单只有 Editor，本批继续复用包含单面 Quad 修订的同源 `9f338fe` 三件套，重新计算清单与二进制哈希均一致。

| 用例 | 判定与实测 |
| --- | --- |
| P3D-01 | 通过。双端 Seed 7、F0–F8 计数、存量和每相机提交数一致。主发射器出生序号 0、1、4，循环首发 F4。F0–F8 提交数依次为 0、2、2、2、2、2、2、0、1。 |
| P3D-02 | 通过。父级出生位姿改变后，旧粒子延续原轨迹，新粒子采用新出生位姿。双端 8 个世界中心／颜色／边长样点对真值最大误差约 1.52e−7，双端最大差约 1.12e−7。F1 零 Alpha、零尺寸共存活 2 粒，提交 0；F2–F7 可见四边形数均合约。出生方向通过位移与中心取证。 |
| P3D-03 | 通过。透视、正交、Roll 90° 在 F2 均提交 2，DepthBlend 提交 20。双端 HDR 的 27 个相机 UV／覆盖探针及 16 个遮挡、Alpha／Additive、层序探针，相对真值与跨端最大误差均为 0 LSB。阶段顺序一致，透明网格先于粒子，粒子先于后处理；两模式均为 LessEqual、depth_write=false。Editor 两个深度预览检查点不变，GPU 定向测试复核了两模式的遮挡、等深和深度预览全图。最终合成帧另有差异，最大通道差 129、最多 1517 个像素变化，§5 的 2 LSB 门限应用于线性 HDR 探针。 |
| P3D-04 | 通过。正式 Editor 作者／预览 5/5，编辑、撤销／重做、保存重开与 Play／Stop 恢复通过。生产 Cook、Windows 打包和完整归档及 Sprite 回读均退出 0。 |
| P3D-05 | 通过。子单 `subtask_61e59298` 的 me-vfx 10 项、me-scene 6 项、me-render 上限 1 项及旧档定向复跑 1 项通过。双发射器争抢、死亡回收、尾部序号 3、独立 2D 池通过。CPU 相机可见候选的 Game／Scene 压力帧 alive 和 submitted_quads 分别为 16384／4096。旧 RON 和 MSCENE51 的 2D 作者字段、引用和层级等价，3D 缺省为空。旧档另一次编译因共享缓存 smallvec／serde_core 依赖缺失退出 101，单库重试退出 0。 |
| P3D-06 | 通过。原始验收时未通过完整门禁，后续诊断补验结果见文末。历史与本候选的 Editor、Player 各六对规定帧均为整帧 RGBA8 零差；另有 Editor Sort F2 零差。四个 2D 检查点的四路发射器计数和首尾序号一致。Player 六对规范化事件完全一致，包含报告可见的排序键，且没有新增 `particle_3d` 段。该版 Editor 专用入口不导出这些基准帧的绘制事件，两端也缺逐粒子排序清单，无法确认完整排序及 Editor 空路径事件。待程序补齐可与历史比较的无头探针后，仅重测该缺口。 |

### 交叉复核命令及证据

- 重新对账 Editor Game 和 Player 的原报告、逐步状态、每相机提交数及规格样点，Python 会话退出 0，见 `E/cross-review/p3d-01-02-cross-host.json`。独立脚本自检 `python -B scripts/test-particles-3d-audit.py` 退出 0，5 项通过。
- 初次 Player 抓帧把 `--replay-step` 设成了固定步编号，该参数实际选择绘制事件。复核以 `C/me-player.exe --project E/package --scene assets/scenes/<场景>.mscene.bin --width 384 --height 256 --frames <F> --frame-debug-capture <目录> --replay-step <事件ID> --no-gpu-timestamps`重抓。三相机 F2 选事件 1，DepthBlend F0／F2 选 6／22，五次均退出 0。五组 HDR 预览逐像素一致。线性读数来自 HDR 颜色预览按 sRGB 转换，深度读数来自深度预览和绘制状态。
- `cargo test --locked --offline -q -p me-render --lib particle_3d_hdr_depth_uv_blend_and_empty_path -- --nocapture` 退出 0，1 项通过。Vulkan / AMD Radeon RX 6800 XT，`Rgba16Float → Rgba8UnormSrgb`，独立渲染夹具最大通道误差 1/255。其余跨包定向回归的实际命令、退出码和日志指纹见 [预算与旧档回执](subtask_61e59298.md)。
- 历史和候选 Editor 各执行 `me-editor.exe --nographics --verify-particles-2d <工作树内证据目录>`、`me-editor.exe --nographics --verify-physics-3d tmp/docs-artifacts/testing-batches/physics-3d-events-layers/<本次目录> --physics-3d-capture`，四次均退出 0，分别为 8/8。规格帧按 2D 320×180、3D 1280×720 解码为 RGBA8 比较。两个入口分别输出发射统计和物理事件／截图，未输出上述基准帧的渲染事件。实际命令及证据目录在 `E/cross-review/editor-baseline-runs.json`。
- 历史和候选 Player 针对 `E/p3d-06/history-player/runs.json` 的六个同参数用例，执行 `me-player.exe --project <相同夹具副本> --scene <场景> --width <宽> --height <高> --frames <F> --frame-debug-capture <目录> --no-gpu-timestamps`，12 次均退出 0。去除计时字段后按事件全字段比较，两版排序键一致，无新增 3D 粒子段。普通抓帧日志的 `Particle2D` 行与两版 Editor 发射统计逐项相等。

| 复核证据（相对 E） | SHA-256 |
| --- | --- |
| `cross-review/p3d-01-02-cross-host.json` | `6e0db098facda8e6483a7e4ac1b560d1ac8892452a2320dab6380289aa4d0170` |
| `cross-review/p3d-03-attachments.json` | `50e8d7482dc084a3532f5842e30cfaca9f7a8f0aa1e3710163a0f3a6f75bf7fd` |
| `cross-review/render-gpu.log` | `7b2cace7c71b17b608f0e4ffac04de46c37054c5329f55b1595ab1c36c249e24` |
| `cross-review/editor-baseline-runs.json` | `185a4ff13222a8044b19ddd760828795802cd4bfd8010098985d29dfefb9ca88` |
| `cross-review/p3d-06-editor-pixels.json` | `f5556536c1fd0ffb05431e3961565df44d5ac498379d3d3dfd85a3dbdf83d758` |
| `cross-review/p3d-06-player-events.json` | `4f0f4d3358e3baab0f7377a8ca420d904a063ca47714b70abde08c3502b01665` |
| `visual-handoff.json` | `fc2ce8717877037b5d6dfbd967933e9bbd1f2061cb503c3451f67bdf7911f9b2` |

`E/visual-handoff.json` 已登记 `task_7d98b273` 可引用的同源帧、事件、命令及指纹。P3D-06 补验通过，可将原同源生产候选和此清单交 task_7d98b273 视觉走查。

## P3D-06 诊断 Release 补验

生产候选仍为 `9f338fea88f18520c13092c9d43c9f2fcd86aa80`，上述 P3D-01～05 与原始像素和 Player 事件回执保持有效。基线 `7355b4abb6f7e4d48caa8962a43c1716474f33a6` 与该候选分别以 `git archive` 导出源码，仅覆盖诊断提交 `76113a86bf03f0ad4effd83a6298b1e9d429cd6e`、`cbaac402c2e4a24d71e1a32b9641034b14acfa5b` 的 crates 文件；两版本各两组诊断 preimage 检查全部退出 0。诊断构建仅用于取证，不替代生产候选。

共享根目录 `G:/work/github/MEgine` 下的诊断清单与程序：

| 目录 | 清单 SHA-256 | Editor SHA-256 | Player SHA-256 |
| --- | --- | --- | --- |
| `tmp/shared-release-candidates/p3d06-diagnostic-7355b4a` | `606570662a69571787694a1295f514a8b62f9ca354dd023542f7526847222415` | `52351cb63813fe6dc8520f372259cff043a6bedeb5030adb0604baac5072a659` | `e91e0f9762db968d776ab6d106a6a360c4b2d37942000d8e9fd659d045672e4a` |
| `tmp/shared-release-candidates/p3d06-diagnostic-9f338fe` | `fa9b4060fec04341dbfae556b40466c24313097d6b6ceca7fbcbd803b36ffaa9` | `1657eb09edb04e4733897b3a10d1eb1ffd0a756cc285f5647b6244ba3fada233` | `f4805b60877eae1cb57a56ece0b1bec2c835f6e9e97cf56300436e8791fe2073` |

两个临时源码目录分别执行 `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player`，成功退出 0；共享 `target`。候选首次及首次重试因 `me_vfx::ParticleSimulation3D` 缓存解析错误退出 101；单独 `cargo build --locked --offline --release --message-format=short -p me-vfx` 退出 0，刷新该临时源码文件时间戳后重试全部成功。日志位于 `tmp/docs-artifacts/task_7f6f6a1a/p3d06-{baseline-diagnostic-build,candidate-diagnostic-build,vfx-rebuild,candidate-diagnostic-retry,candidate-diagnostic-retry2}.log`。

`crew-build -- python -B scripts/verify-p3d06-submissions.py --project . --output G:/work/github/MEgine/tmp/docs-artifacts/task_7f6f6a1a/p3d06-frozen --baseline G:/work/github/MEgine/tmp/shared-release-candidates/p3d06-diagnostic-7355b4a/me-editor.exe G:/work/github/MEgine/tmp/shared-release-candidates/p3d06-diagnostic-7355b4a/me-player.exe --candidate G:/work/github/MEgine/tmp/shared-release-candidates/p3d06-diagnostic-9f338fe/me-editor.exe G:/work/github/MEgine/tmp/shared-release-candidates/p3d06-diagnostic-9f338fe/me-player.exe` 退出 0，输出 `PASS: 9 frame cases per host, 2 binary pair(s)`，28 次无头子进程均退出 0。Editor 基准帧绘制段与事件、双端逐粒子提交顺序和实际实例区间跨版本差异为 0，无新增 3D 粒子段。Main F0/F1/F3、Blend F1、Sort F0/F2、CapacityPhase F2、Physics F0/F60 的粒子数分别为 0/3/4、4、0/4、8、0/0。原始报告与完整命令在 `tmp/docs-artifacts/task_7f6f6a1a/p3d06-frozen/summary.json`，SHA-256 `0af2852e91799c3f99fb3e69d1e91dcec18bf734f2dc5bb795dbf1029e85fe7c`。

原生产候选像素对账 Editor 7 项、Player 6 项变化像素和最大通道差均为 0；原冻结候选与 `E/visual-handoff.json` 可交 `task_7d98b273`。视觉走查尚未执行。
