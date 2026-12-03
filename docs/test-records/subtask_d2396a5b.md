# subtask_d2396a5b · 3D CPU 粒子双端共用固定场景与像素探针

## 交付

- `assets/particles-3d/meproject.ron` 和 `assets/particles-3d/assets/scenes/` 提供共用项目及六个 MSCENE52 场景。项目、六个场景、一个脚本和三张 Sprite 各有独立 `.meta`，共 11 对。
- `FixedStep` 固化 P3D-01 主计数、出生序号 0／1／4 和循环余数首发 F4。`WorldSpace` 使用 `assets/particles-3d/assets/scripts/WorldSpacePose.js` 在 F4 固定步写入父级新位姿，覆盖 P3D-02 两次世界空间出生、每粒四个年龄样点及两个零值发射器的存活与跳绘。
- 三个 `Billboard*` 场景共用相机／粒子稳定 ID 和同一非对称切片，核对 P3D-03 透视、正交和 90° Roll。`DepthBlend` 共用 F0／F2，覆盖前后与半遮挡、等深通过、Alpha／Additive 深度写入、透明网格层位、红绿远近翻转、等深层级及出生顺序，以及跨纹理／混合模式交错。
- 探针、输入和预期值见 `assets/particles-3d/contract.json`。场景、稳定 ID、尺寸、固定步、线性目标转换、曝光／后处理／MSAA 隔离和批次命令见 `assets/particles-3d/README.md`。

## 本次快速检查

原始证据位于 `tmp/docs-artifacts/subtask_d2396a5b/`。

| 命令 | 实际结果 |
| --- | --- |
| `python -B tmp/docs-artifacts/subtask_d2396a5b/verify_fixture.py` | 退出 0。核对 6 个场景、11 对已暂存资产、3 张 PNG 与切片及引用、2 条固定步计数、24 个 UV／16 个深度与混合探针、3 个基线 blob。回执 `static-check.log`。 |
| `node tmp/docs-artifacts/subtask_d2396a5b/verify_world.mjs` | 退出 0。两次新会话各仅在 F4 写入一次位姿，从采样槽复算 8 个世界状态样点与 8 帧存活／提交计数。回执 `world-check.log`。 |
| `npm run check:asset-meta` | 退出 0。86 个适用资产，缺失、未跟踪、错误均为 0。夹具的项目、场景及 PNG 侧车亦由上列分片检查覆盖。 |
| `crew-build -- $cli cook tmp/docs-artifacts/subtask_d2396a5b/project` | 退出 0。以夹具副本读取项目及场景，Cook 产出 3 个纹理缓存。CLI 使用共享目标目录内的 `debug/me-cli.exe`，回执 `cook.log`，SHA-256 为 `85d2f895587718c66e8b2ad5695a13109f60eebe470ce9301f9e94673424d83a`，CLI SHA-256 为 `03607816be9ba845fed02a22d668968ef827d48ced60da2825527890fc67e701`。 |
| `git diff --cached --check` | 退出 0。 |

输入 SHA-256 为 `f3568d9a7be89f982b01c13bf1a905400f4c6a66d4a0512225f77c2097c97f29`。计算范围为 11 对资产及 `contract.json`。按相对项目路径排序，拼接 UTF-8 路径、NUL 与文件 SHA-256 的原始 32 字节后再做 SHA-256。

## 待批次验证

- 当前工作树的 Editor／Player 源码和已有 Debug 二进制尚无 `--verify-particles-3d`／`--particles-3d-report`。使用集成候选跑双端固定步、世界位姿、颜色和 `main_depth` 对账，记录实际提交数及绘制事件，核对无深度写入。按夹具 README 命令取证。其间预期值来自可复算的场景输入，运行时输出、截图及原始报告待录。
- P3D-06 复用功能前 `a5086ad4a96576643dbb2a26ce3b2b9d8c6d12e3` 的 `assets/particles-2d/scenes/{Main,Blend}.mscene.ron` 和 `assets/physics-3d-events-layers/scenes/Main.mscene.ron`。三个场景的基线 Git blob 与当前输入一致。待补功能前和候选的二进制指纹，同适配器、驱动、格式、配置和步号下的 RGBA8 字节及 2D 计数／排序／事件，核对零像素差异和零新增 3D 粒子绘制段。
- 像素风险集中在候选图形管线的线性 HDR 附件读回及深度／透明层位。以 384×256 单样本附件数据判定 P3D-03，截图和原始报告落在 `tmp/docs-artifacts/`。本单复用现有 CLI 和共享缓存，批次负责 Release 冻结及双端验收。
