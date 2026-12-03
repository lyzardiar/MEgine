# task_20f0c6f8 · 2D 相机堆叠 CS-03／05／06 双端验收

## 候选和范围

按 [相机堆叠规格 §5～6](../designs/camera-stack-2d.md) 使用冻结候选 `016b3e1dfa3fe82dfd630b1296b51d53f36c6be8`。复核构建前后源码状态、Git 树、Cargo 清单和锁文件、构建日志、Rust 1.100.1、Windows x64 MSVC Release 配置及产物大小与 SHA-256。冻结候选工作树实时检查为干净。复用 `cs02-07/inspector/project/assets/scenes/cs02-ab.mscene.ron` 正式保存件、CS-01／04／09 夹具驱动和双端目标分类回执。表单、无按钮遮挡和 WorldSpace 变体均生成在隔离项目。本任务只提交这份记录。

| 产物 | SHA-256 |
| --- | --- |
| `candidate.json` | `1425b3dfe350bd98b656394f6eae9452817ca330365aa22ebe6dadba4c7ba2d3` |
| `me-editor.exe` | `3db2802cc1b56398c6ef193102c2f102dd3ab08dd421593c19206944e21f8bbe` |
| `me-player.exe` | `6c7f7bccdab69415eea82f4be694ef958d02364a06de5ad60d6cb3baf52fc07d` |
| `cs02-ab.mscene.ron` | `bccc5cac9ab44adf33762e470f15ebb25b5cd0b92742223d6f1c14730ad12d1d` |
| 复用的 `target-classification.json` | `5cac71e01ff6c9c941b201fb30b04c0d576f264275a2833d24d72f03908ec055` |

## 实测判定

**CS-03、CS-05、CS-06 通过。** Editor／Player 共完成 30 次离屏运行、86 个探针快照，宿主退出码均为 `0`。AMD Radeon RX 6800 XT／Vulkan 下，15 组跨端终帧和 30 组同宿主帧调试末步的最大通道差均为 **0 LSB**。

| 项目 | 双端结果 |
| --- | --- |
| CS-03 Resize 和零尺寸 | `320×180→400×240` 后，新中心为 `[137,188,137,255]`，白标记到 `(280,80)`，旧标记点黑。Q 从 `(80,90)` 移到 `(120,120)`，同一输入帧内 Resize 后的第一次点击只触发 Global 一次，下一输入帧发送首次点击的对照结果相同。按住 B 切至 `0×0`，每端恰出现一次 `ZeroViewport`。恢复到 `320×180` 后，在 B 仍可拾取的原坐标发送迟到松手，累计点击保持 `0`，新按放才使 B 增加 `1`。 |
| CS-05 单次输入及阻挡 | AB 四个采样点为白／青／黄／红，分别只触发 Global／B／A／Base 一次。BA 使 `Q+(15,0)` 变黄并只新增 A 一次。全局图像无按钮时挡住下层，关闭 `raycast_target` 后只触发 B 一次。聚焦 A 后发一个 Backspace 脉冲，A `xy→x`、变更计数 `1`，其余三框为 `xy`、变更计数 `0`。持有 B 时重排，原地松手零点击，新按放由 A 接收。持有 B 时停用 B，每端恰出现一次 `CanvasInvalid(CameraInactive)`，随后松手零点击。 |
| CS-06 Canvas 归属和过滤 | 四个 WorldSpace 根的所属相机依次为 `101／102／103／101`，三个 Camera Canvas 归各自成员。按相机核对 Frame Debugger 阶段和图元来源，World 根各提交一次。同相机重叠由 Camera Canvas 获胜，晚序 B 的 World Canvas 在与早序 A Camera Canvas 重叠处获胜。清除 B 的第 5 层掩码后，B World 消失且该点改命中 A，B Camera 仍出图并接收点击。 |
| CS-06 辅助目标隔离 | 把 B 分类为 `AuxiliaryPresented` 或 `AuxiliaryUnavailable` 后，双端主屏名单只剩 `101→102`，B 的 World／Camera Canvas 均退出绘制和拾取；恢复后由 B World 重新命中。停用 Base 后把当前后备 ID `107` 分别切到两种辅助类别，屏幕计划实测为 `107→104→104→107`。本候选按规格执行分类隔离，实际 RenderTexture 生产和顺序待对应宿主接通。 |

## 命令和本地产物

`$qa` 指主工作区 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-016b3e1/cs03-05-06`。从任务工作树执行下列命令可完整复跑，`--reuse` 可复用相同 argv、脚本和场景指纹的运行日志，补齐缺少的场景。

```powershell
crew-build -- python -B "$qa/verify-cs03-05-06.py" --output "$qa/run-20f0c6f8-repro"
crew-build -- python -B "$qa/verify-cs03-05-06.py" --output "$qa/run-20f0c6f8-final" --reuse
```

首轮结论留在 `run-20f0c6f8/acceptance-first.json`。当时驱动退出 `1`，14 条断言涉及停用捕获原因、把有输入框的 Camera Canvas 少计一个图元来源，以及将实际后备候选误设为 ID `104`。依据原始报告修正后，将纯 World 夹具和带正式文本绑定的表单夹具独立，按实际选中的 ID `107` 重跑辅助分类，并加测同帧 Resize＋点击。最终驱动退出 `0`，零失败。

`run-20f0c6f8-final/acceptance.json` 保存每次 Editor `--nographics --canvas-stack-probe` 与 Player `--headless-capture --canvas-event-script` 的完整 argv、退出码、逐步点击／编辑／取消账本、归属、帧调试阶段和产物路径及指纹。最终回执 SHA-256 为 `e6be312050b1155656cc3a81b630f6f62f6b2d9d8fd015a03f2a38bfa68513ea`。驱动 SHA-256 为 `85b31525fedc62219d850bcbde02fa55d0c3915e1c702b84826b305ec448a9f5`。
