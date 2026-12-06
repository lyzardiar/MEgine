# task_ef44dd99 · LR-06 归档像素与旧场景回放

规格为 `docs/designs/line-renderer-2d-round3.md` §5 LR-06／07。问题基线为 QA 回执 `e7c3eef2641efdc87c8ce916be9e0a56ad47d80d`。

## 像素真值与修复

- 四个状态共用点序 A=(-4,0)、B=(-2,-2)、C=(0,4)。256×256 画面中的 (96,96) 对应世界中心 (-1.96875,1.96875)，到 AB、BC、CA 的垂距分别为 2.828427、1.225383、0.044194。CA 上的投影分数为 0.4921875，处于边的内部。半宽为 0.375，像素仅被闭合边覆盖一次。
- 线性直通 RGBA (0.125,0.25,0.625,0.5) 在不透明黑底做 source-over，得到线性 RGB (0.0625,0.125,0.3125) 与 alpha 1。按标准 sRGB 传递函数编码并四舍五入为 RGBA8 (71,99,152,255)，落在既有 ±1 容差内。若先将作者 RGB 当作 sRGB 解码再混合，计算会得到 QA 旧实测 (20,44,116,255)。
- `crates/me-gpu/src/ordered_quad.wgsl` 让折线材质保留线性直通颜色。场景字段、点序、变换后的世界 Z 与各状态整帧 RGBA8 比较沿用原探针。

## 冻结的旧档矩阵

- 归档接入提交 `520bfcf73c0bc1774ec69c9ddceadd43a23f9bc8` 的父版 `06dd102d6b4b0dc7515ff84b928a7af009fb9703` 和集成提交 `b27071d1db8efbc303a9105178ec79892dfd9f06` 的主线父版 `2bcf5b9285101ab5b59ba96d8b920efe8ec6123c` 都是 schema 61。因此 `MSCENE61` 同时覆盖指定历史格式和接入前上一版。接入后首次写入 `MSCENE62`。
- `crates/me-scene/src/format/fixtures/line-renderer-legacy-v61.ron` 与同名 `.bin` 均来自 `6bf8a3eece9a5ed891de11951177e576213c6b72` 的 DD-06 离屏回放。旧版引擎先保存并重开 RON，再将其编码为 `MSCENE61`。原始文件保留在归档夹具目录。

| 档案 | SHA-256 |
| --- | --- |
| 旧 RON | `8f0aa0ed42f8c3644ccb3055b76d7102b43b41ecf268995f5c2fcb898919acbf` |
| MSCENE61／接入前上一版 | `a9e0b74c0242fbd1317e36ba12e501e129513f90f086bb97e9e8156cad3425b7` |

- `crates/me-ui-bridge/src/line_renderer_2d_evidence.rs` 固定这两行及原始 BLAKE3 指纹，校验全部 16 个原实体记录和两种格式的迁移结果。两份原字节分别以 `.mscene.ron` 和 `.mscene.bin` 进入正常文档加载；各有独立 PNG，并比较整帧。
- 旧档唯一脚本闭包为 `assets/canvas-drag-drop/scripts/DragDropFixtureController.js` 与原 `.meta`，GUID `6e25a5e7-a407-5247-870c-4ca49b3d74af`。脚本和侧车分别与来源提交的 Git blob `545e6f1c9f301ef60d063a70feb37b5ba95682d5`、`aad8cff3ad3d8a7391e4f3dc88b04c192a59a1f1` 逐字节一致，并保留作者路径交给 Player 正常预检。

## 定向检查

- `git diff --check` 退出 0。独立数值计算重现正确及旧实测像素，退出 0。用 Git 历史核对接入前 schema、资产 blob，并以 SHA-256 核对工作树中的两份旧档。
- `cargo run --locked --offline -q -p me-player -- --nographics --verify-line-renderer-2d tmp/docs-artifacts/task_ef44dd99/player` 复用共享 Debug 缓存，退出 0。AMD Radeon RX 6800 XT / Vulkan，256×256。Player 35/35，通过 LR-01 至 LR-04 的 29 个状态及 LR-06 的 6 个状态。
- `before-transform`、`before-save`、`reopened`、`binary-loaded` 的折线字段、点序与世界 Z 均匹配，均提交 1 次绘制、7 个三角图元。(96,96) 均实得 (71,99,152,255)，整帧逐字节相同，解码 RGBA8 BLAKE3 为 `3424998b85bead326441bf30363678515b9b60c1b81626871ad20113cf752952`。
- `legacy-ron` 与 `legacy-v61` 均完成正常加载和脚本预检，原有 16 个实体记录等值，折线实体／绘制／图元均为 0。两份迁移档整帧逐字节相同，解码 RGBA8 BLAKE3 为 `21a985c6de2db956373373619c2711f03c96b1ce00cc625dc4b1aec72acb52f2`。暂存回放用的两份档案 SHA-256 与上表一致。
- 本地产物 `tmp/docs-artifacts/task_ef44dd99/player/`。其中 `report.json` SHA-256 为 `bd5cc584ec1c2ef4c6e9140257e7101919d019e43431253655a16750fafd8851`。

## 待正式复验

- 原 QA 单 `task_4ec9bd36` 以同一集成 SHA 生成共享候选，对 Editor／Player 执行 `--nographics --verify-line-renderer-2d <out>`，复验 LR-06 与 LR-07。风险集中于双端实际目标的颜色空间、旧档正常预检与旧画面一致性。
