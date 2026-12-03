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

## 待合并的验收证据

P3D-01～03 仍需核对双端每步状态、每相机提交数、线性 HDR 与深度的完整证据；P3D-05 需执行预算、旧档和跨包回归；P3D-06 需核对 Editor 历史与候选的逐帧 RGBA、双端 2D 计数／排序和空路径绘制事件。全部结论汇总后提供 `task_7d98b273` 视觉走查。
