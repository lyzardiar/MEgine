# 2D 粒子序列帧验收夹具

| 场景 | 验收点 |
| --- | --- |
| `LifetimeLoop` | F0～F11 三种固定步推进、包裹与到期行为 |
| `CapacityPhase` | 固定种子 7 的请求序号与容量淘汰，以及固定种子 10 的两种画家混色顺序 |
| `EmptySlotSolid`、`EmptyTable` | 白／青 Solid 槽与外层黄色 Sprite 回退 |
| `MissingSliceLoop` | 隔离副本移除 #2 后的局部缺帧、去重、重绑撤销及 Player F0 预检 |
| `ClampStart`、`InvalidParameters`、`NarrowPages` | 删除钳制、修复草稿和 200 px 控件门禁 |

`FlipbookStrip.png` 为 32×8 sRGB 源图，按 ID 1～4 保存红、绿、蓝、黄四枚 8×8 Nearest 切片。`FlipbookLinear.png` 在独立的线性图集页提供全强度绿、黄。B 的重叠发射器按 sRGB、线性交替引用切片。Editor 用单槽绑定记录 F2～F4 的 Frame Debugger 提交顺序、绑定页和烘焙页。上／中跑道保留种子 7 的 PCG 相位真值。

在候选提交的仓库根目录执行，Python 环境需要 Pillow。

```powershell
python -B assets/particles-2d-flipbook/verify.py --check-assets
python -B assets/particles-2d-flipbook/verify.py --editor <me-editor.exe> --player <me-player.exe> --baseline-player <pre-flipbook-me-player.exe>
```

`--baseline-player` 用于 C4 与序列帧接入前的二进制对账。省略时仍检查当前候选保存前后 F0～F10 的诊断行和像素，接入前二进制对账列为未测。脚本执行 Editor 入口 `--nographics --verify-particles-2d-flipbook <out>`，再调用 Player 的常规固定步抓图入口。每次运行保留 `tmp/docs-artifacts/testing-batches/particles-2d-flipbook/<run_id>/summary.json`，记录候选哈希、调用参数、真实退出码、断言和像素差统计。临时工程、图集页和 PNG 随运行结束回收。

规格见 [系统规格 §5](../../docs/designs/particles-2d-flipbook.md#5-双端固定步夹具逐帧帧号与像素真值及后台验证规程) 和 [UE 规格](../../docs/designs/particles-2d-flipbook-ue.md)。
