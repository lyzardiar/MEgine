# task_404c6a0d｜渲染纹理双场景与像素探针夹具

## 交付范围

- `assets/camera-render-texture/` 提供 `IsolationAndResize.mscene.ron`、`FeedbackLoopAndRecovery.mscene.ron`、`MiniMap256` 和 `Mirror128` 描述符、三张纯色 Sprite、双切片 `OriginalSliced.png`、Play 缩放脚本、探针表及对应的 10 个版本 2 侧车。场景归档采用资产组接入的 v58，GUID 依据固定资产路径派生。
- `pixel-probes.json` 给出两档分辨率的坐标与 RGB 容差、40,000 像素污染扫描、同帧 Resize／Stop、反馈告警、透明空闲、缺图边框与双端分流。Sprite 见证使用独立对象 `UiImage_OriginalSprite`（ID 24），区别错误切片、拉伸和九宫格。恢复检查比较五个采样点及整个 96×64 矩形。
- `scripts/generate-camera-render-texture-fixtures.py` 重生成两个基准场景及配套资产，在临时工程中物化运行状态。`scripts/check-frost-asset-meta.py` 检查夹具两侧暂存状态、侧车版本、导入器与 GUID。

## 下游复现

在仓库根目录执行以下命令。每次使用新的项目目录，`--project` 会建立可直接加载的 `meproject.ron` 和工程内资产路径，并输出启动场景路径。

```powershell
python scripts/generate-camera-render-texture-fixtures.py --check
$run = "tmp/docs-artifacts/testing-batches/camera-render-texture/run-$([guid]::NewGuid().ToString('N'))"
python scripts/generate-camera-render-texture-fixtures.py --project "$run/S1-B" --state S1-B
python scripts/generate-camera-render-texture-fixtures.py --project "$run/S2-5" --state S2-5
```

- `S1-A` 是未挂脚本的基准快照。走查 Resize 和 Stop 时，在同一个 `S1-B` 工程先获取 Play 前的 S1-A，再触发 Play 并取首个 Resize 帧，随后在同一进程执行 Stop 并取第一帧。`S1-Stop` 生成同样的输入，最终帧由真实 Stop 产生。Resize 由脚本的 `onStart` 发起，引用描述符保持 256×256。
- `S2-1` 是带自环的基准快照。从同一进程走 `pixel-probes.json` 的动作顺序可核对告警去重、重武装、同帧恢复和撤销。独立 Player 可分别使用 S2-1～S2-5 快照。S2-5 仅将监控图像改绑到不存在的 `MissingRT.rendertexture.ron`，撤销恢复到 S2-4。
- `Sprite-Restore` 提供九宫格原图起始态，供正式绑定、清除、撤销和重做入口原地操作。素材左半为错误切片对照，右半的九宫格四边各宽 4 px，并使用不同色块。运行结束清理本次临时工程与抓帧。

## 本次快速校验

| 命令或操作 | 实际结果 |
| --- | --- |
| `python scripts/generate-camera-render-texture-fixtures.py --write` 和 `--check` | 退出 0。20 个源文件及侧车逐字节一致，9 组临时工程分别生成两次并逐文件比对。 |
| `npm.cmd run check:asset-meta` | 退出 0。111 个受支持暂存资产含本任务 10 对，缺失、未暂存和错误均为 0。 |
| `git diff --cached --check` | 退出 0。 |
| `python -B tmp/docs-artifacts/task_404c6a0d/check-baseline-geometry.py` | 退出 0。旧版无头 Player 使用临时 v57 兼容副本，1280×720 与 1024×768 各通过 9 个主屏／九宫格探针，远端 128×128 通过 4 个几何探针。原始 v58 场景同一 Player 退出 1，报 `unsupported scene schema version 58`。 |

抽检脚本和日志位于 `tmp/docs-artifacts/task_404c6a0d/`，临时工程和抓帧已清理。抽检 Player 为共享 `target/release/me-player.exe`，SHA-256 为 `e5021bd546f3329137e1e0e9f645b3d3eeda28fa89bdd6eaaa726071a0b37114`。

## 待共享候选验证

QA 单 `task_d77c1f64` 需提供同时包含 v58、RT 生产消费、作者入口和本夹具的 Windows x64 Release Editor／Player。用 `me-editor --nographics --verify-camera-render-texture <out_dir>` 和 `me-player --project <project> --headless-capture <png>` 复核真实 RT 像素与诊断、Stop 首帧、Sprite 事务、12 对全幅比对和 S2-5 Player 拒绝。旧 Player 抽检仅覆盖几何。
