# task_bc3a2336 · 3D 导航链接 Scene 方向箭翼

## 变更与验证范围

- `crates/me-editor/src/nav_actions/link/overlay.rs` 为箭头分组设置 Scene 视口尺寸。箭翼使用视口局部坐标，带尺寸的分组可通过 UI 合成器的子树裁剪。作者箭头、查询箭头和端点手柄共用该绘制入口。
- `crates/me-editor/src/headless_nav3d/narrow/link.rs` 增加同视角的单向、双向和反向查询帧，以及短段和终端无投影帧。检查失效状态文案及箭翼清除，沿用原有陈旧网格帧。
- `scripts/check-navmesh-link-3d-pixels.py` 检查成帧中投影线两侧的箭翼像素。基线记录从 Git 历史 `81331f6:docs/test-records/task_82c18d8a.md` 读取。用其原始 U04 和 U05 帧复查时，两处箭翼区域上下计数均为 `0 / 0`。

## 定向回放

在任务工作树执行。产物保存在主工作区，使用继承的共享 Cargo `target/`。像素脚本使用 Python Pillow。

```powershell
$stage = 'G:/work/github/MEgine/tmp/docs-artifacts/task_bc3a2336'
New-Item -ItemType Directory -Force -Path $stage | Out-Null
cargo run -q -p me-editor --message-format=short -- --verify-static-navmesh-3d $stage --nographics --nav-link-ui --nav-ui-frames
python scripts/check-navmesh-link-3d-pixels.py $stage
```

## 实测结果

- Cargo 无头回放退出 `0`。NL3-U01～U07 共 `7` 项通过、`0` 项失败，生成 `12` 张 `880×640` 合成帧。U04 的单向、双向和反向查询使用同一相机及 Scene 矩形 `(304,177,372,439)`。短投影保留 `S ↔ E`。U05 验证终端失效时保留有效起端投影，显示 `End cannot project`，并清除箭翼。陈旧网格保留 `Out of Date` 提示和两枚可通行箭头。
- 像素脚本退出 `0`，`5` 张定向帧通过。使用上游 U04 和 U05 原始帧替换同名场景的帧时，脚本退出 `1`，两张旧帧均因缺翼失败。

| 合成帧 | 反向箭翼像素（上、下） | 正向箭翼像素（上、下） |
| --- | --- | --- |
| `nl3-u04-one-way.png` | `0, 0` | `5, 5` |
| `nl3-u04-both-ways.png` | `5, 5` | `5, 5` |
| `nl3-u04-reverse-query.png` | `6, 4` | `0, 0` |
| `nl3-u05.png`（陈旧网格） | `5, 5` | `5, 5` |
| `nl3-u05-invalid-end.png` | `0, 0` | `0, 0` |

关键帧、短段帧 `nl3-u04-short-span.png`、回放日志 `author-replay.log`、检查 `direction-pixels.txt`、旧帧复核 `baseline-pixels.txt` 和帧清单 `frames.sha256` 位于主工作区 `tmp/docs-artifacts/task_bc3a2336/`。`direction-pixels.txt` 的 SHA-256 为 `f4b6c7f99b96221c51c604d0ea60d69a33f1df664147649628985c470b697137`，`frames.sha256` 为 `89665842d2a94d614120b9bb5a32ccbdc9b7e50bab529d73735c45c482a01404`。

## 待批次验证

- 独立 Player 隔离和跨包回归留待批次验证。像素窗口绑定到本回放的 `880×640` 固定视角，调整夹具布局或相机时需复核采样坐标。
