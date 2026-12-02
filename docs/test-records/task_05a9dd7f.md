# task_05a9dd7f · Sprite Mask SM-01～04 双端像素补验

按 `docs/designs/sprite-mask-2d.md` §5 及 `assets/sprite-mask-2d/repros/sm-truth.json`，复用 `task_310a3af8` 冻结的 Windows x64 MSVC Release `5a08bf44c7d5713a8589b0e5acfa1140310bc4be`。冻结前后源码树一致且干净，复核 Rust／Cargo 1.100.1、Release ThinLTO、16 codegen units、共享 target、构建日志及双端 SHA-256。候选清单 SHA-256 为 `224061fbd86c032742accbc5b2027fbaff8a6054b781ff715c5104cd38285052`。当前工作树含后续宿主探针提交，夹具输入与候选一致，执行范围限定于原冻结双端。

| 用例 | 320×180 与 640×360 实测 |
| --- | --- |
| SM-01 | 同层、跨层范围上下界与 Inside／Outside／None 矩阵通过。80 帧均退出 0。 |
| SM-02 | 接收者同序交换及遮罩交换的颜色／孔径通过。12 帧均退出 0。逐点遮罩赢家留给含 `--verify-sprite-mask-evidence` 的专门宿主候选。已有 `task_5d7116b4` Editor Debug 回执作为历史对照。 |
| SM-03 | 重叠、孔径、撤去 M2、Alpha 0／127／128 边界通过。20 帧均退出 0。 |
| SM-04 | X／Y 镜像、负缩放、旋转、Sliced／Tiled 通过。32 帧均退出 0，8 份多分块绘制报告无模板写入。 |

144 帧合计 260 个纯色真值采样，逐通道最大差 0 LSB。蒙皮补充 12 帧均退出 0。以隔离副本复用 `Bend.mscene.ron` 的 TwoJointArm、SpriteSkin、原 Rig 与切片，禁用其他绘制对照时只保留手臂和遮罩。两端 Frame Debugger 均显示该切片的四个投影三角实例，Player 蒙皮报告记录六个顶点。Inside 与 Outside 对无遮挡帧的四组颜色分割误差均为 0，模板写入数均为 0。Editor／Player 在蒙皮边缘各档相差一个非黑像素的覆盖计数，分割断言在各宿主独立成立。

证据根为主工作区 `tmp/docs-artifacts/testing-batches/sprite-mask-2d/task_310a3af8/release-5a08bf4/sm01-04/`。在 QA 工作树运行 `python -B <证据根>/run-matrix.py`、`python -B <证据根>/run-skinned.py`、`python -B <证据根>/verify-receipt.py`，最终均退出 0。矩阵驱动复用 `release-1200d91/sm01-04-run.py` 的场景变异函数。Editor 走 `--nographics --canvas-stack-probe`，Player 走 `--headless-capture`。最初的蒙皮核验因要求报告含文字标签而退出 1，已改为依据实际投影实例及蒙皮顶点报告，首轮索引保留为 `skinned-initial.json`。逐条 argv、帧、采样、退出码和指纹见证据根 `receipt.json`，SHA-256 `6923694daaf267becd5d5ee2fec9801bf923447ff6ec632f882b7d615de2df77`，交 `task_310a3af8` 汇总。
