# Sprite Mask 双档验收夹具

输入按主工作区 docs/designs/sprite-mask-2d.md §5 准备。项目使用 32 PPU、中心枢轴和点采样。320×180 的探针在 640×360 取 (2x+1,2y+1)。MaskSheet 的六个切片和图集使用固定 GUID 与切片 ID。

## 复生成与隔离变异

使用 Python 3.11+ 和 Pillow。在仓库根执行：

```powershell
python -B scripts/generate-sprite-mask-2d-fixture.py generate
python -B scripts/generate-sprite-mask-2d-fixture.py check
$replica = 'tmp/docs-artifacts/sprite-mask-2d/run-01'
python -B scripts/generate-sprite-mask-2d-fixture.py prepare $replica
python -B scripts/generate-sprite-mask-2d-fixture.py mutate $replica repack
```

初次 Bake 将遮罩切片装到 sRGB 第 0 页。repack 在隔离副本添加 2048² 的同色域整页占位纹理。它按现有打包规则先占第 0 页，遮罩切片应到第 1 页。使用同一候选重烘焙并核对清单中的实际页、代际和 SHA-256，以清单路径设置 $page。

```powershell
python -B scripts/generate-sprite-mask-2d-fixture.py mutate $replica atlas-page --page $page
python -B scripts/generate-sprite-mask-2d-fixture.py mutate $replica remove-m2
python -B scripts/generate-sprite-mask-2d-fixture.py mutate $replica restore --page $page
```

页隔离后先采集 SourceFallback，避免自动重烘焙覆盖探针。remove-m2 从侧车和图集声明移除切片 2，其他切片仍可用。restore 放回原纹理身份、图集条目和隔离页。

## 候选回放

repros/sm-truth.json 定义 SM-01～07 的用例、检查点、实体 ID、动作和预期。每个用例从自己的场景开始，同一用例按顺序执行；open 表示清空本用例的场景修改并重新加载。siblings 将给定实体调整为由前至后的相对层级顺序。两个分辨率分别采集。same_full_frame_as 与 frozen_replay_same_as 对同尺寸全帧 RGBA 比较。Mixed 的 Lit 控制从同一冻结 tick 切换重合位置的同材质接收者，维持灯光、法线与硬阴影输入。Legacy 保留无新字段的 schema 33 RON。

场景用 `sprite_mask_2d.lower` 和 `sprite_mask_2d.upper` 保存排序边界，接收模式保存在 `sprite.mask_interaction`。候选驱动按真值文件接入动作回放。SM-04 蒙皮探针引用现有 assets/sprite-skinning-2d/scenes/Bend.mscene.ron，由候选驱动加装遮罩并对照模板事件。SM-07 的原 IM-01～14 和 CGE-UE-06 走既有回归驱动，Mixed 提供世界与 Canvas 遮罩同帧检查点。
