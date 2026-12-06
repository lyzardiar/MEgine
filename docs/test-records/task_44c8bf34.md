# task_44c8bf34 · Canvas Image 渐变离线像素校验

- 变更路径为 `scripts/verify-canvas-image-linear-gradient.py`。依据 `eb8d1f8` 的 [规格 §5–6](../designs/canvas-image-linear-gradient-round3.md#5-参考像素与验收)。
- 校验器使用 Python 与 Pillow，直接读取各路线的 sRGB RGBA8 PNG。逐像素按中心点取样，在线性空间计算端点插值、纹理／Tint 乘法、覆盖与合成，最后量化。覆盖 CIG-01 的数值矩阵及 CIG-03 的裁剪、软覆盖、Shadow、Outline 和叠加像素。
- 必需路线两两比较整帧，Scene 按探针 ROI 比较 Editor Game。公式与跨路线比较允许 1 LSB，硬裁剪外与独立旧图对照要求零差。透明清屏帧仅比较 Alpha。

## 输入与复现

在候选证据目录准备如下 JSON 清单。图片路径相对清单，ROI 为帧内左上角起算的 `[x,y,width,height]`。可为不同清屏、帧或夹具增加 `frames` 条目。

```json
{
  "frames": {
    "opaque": {
      "routes": {
        "editor_source": "editor-source.png",
        "player_source": "player-source.png",
        "player_cook": "player-cook.png"
      },
      "probes": [
        {"name": "CIG-01-solid-h-reverse", "kind": "opaque", "roi": [12, 20, 4, 4], "reverse": true},
        {"name": "CIG-03-soft-fixed", "kind": "soft-clip", "roi": [36, 21, 1, 1]}
      ]
    }
  }
}
```

- `opaque`、`alpha`、`mixed`、`white` 分别用于规格 C、A、M 和白色渐变。实心与白纹理使用各自的探针名和 ROI。默认 `direction: "horizontal"`，竖向设为 `"vertical"`，反向设 `reverse: true`。
- 普通探针默认从宿主局部 `[0,0]` 取样，子区域用 `local: [x,y]` 记录在规格 4×4 夹具中的偏移。固定 `soft-clip` 为 `s=0.5,t=5/8` 的单像素。可通过 `coverage_image` 提供同坐标透明底覆盖控制图，以控制图经校准的 Alpha 作为 `s`。
- `hard-clip` 校验 `x<2`，`shadow` 校验右移 4 px 的独立投影（规格行设 `local: [4,1]`），`outline` 校验 `[4,1]`，`shadow-outline` 校验该行两效果的合成。祖先模板穿孔或裁剪外可用 `black`，可见子区域用原宿主 `local` 保持原渐变坐标。
- `exact` 使用 `reference` PNG 对照旧图或模板子图，参考区域默认同坐标，可通过 `reference_roi` 指定。透明清屏帧设置 `transparent: true`。可选路线为 `editor_cook` 和 `scene`。若 Scene 视口原点有偏移，为相应探针设置同尺寸 `scene_roi`。

```powershell
python scripts/verify-canvas-image-linear-gradient.py --self-test
python scripts/verify-canvas-image-linear-gradient.py --manifest tmp/docs-artifacts/task_52e82d48/<shortSha>/gradient-pixels.json
```

逐项 JSONL 包含路线、ROI、各通道最大差、差异像素数和首差坐标，同时报告超限像素数及首个超限坐标。退出码 `0` 为清单内比较通过，`1` 为像素超限，`2` 为输入或配置错误。清单决定覆盖范围，候选验收按规格填写各探针。

## 实测与待批次验证

- 自检退出 `0`，以规格字面值通过 117 组比较。覆盖 C 和 A 四方向、透明底 Alpha、非白纹理及 Tint、白渐变、硬软裁剪、红 Shadow、青 Outline、效果叠加、零差对照、异尺寸 Scene 的 ROI 偏移，以及篡改像素后的首差和超限统计。
- CLI 烟测确认一致和 1 LSB 均退出 `0`，2 LSB 和 ROI 外的整帧差异退出 `1`，RGB PNG 和缺少必跑路线退出 `2`。本地输出为 `tmp/docs-artifacts/task_44c8bf34/cli-smoke.json`。
- 待 `task_52e82d48` 使用真实候选捕获和 ROI 清单验证三条路线。模板事件、命中、事务、归档及 Inspector 的检查由候选验收的对应探针执行。
