# subtask_2d36b7e5 · PT2-07 双端像素与排序验收

候选 `2c8ab23f6dd9ed0f4518edd4562c1b987aae4130`，配置 `release x86_64-pc-windows-msvc`。候选登记 `G:/work/github/MEgine/tmp/shared-release-candidates/2c8ab23/candidate.json`。实测 SHA-256：Editor `dd505448fd45ed26db873883158d41e5b547038391e5999916b1db10e012deae`；Player `5713d0614d7f7f8aee012f072b656aa52c3857e564b3aa39c4953dd34106c525`；CLI `3fe00951c7a27b08acc960fa65a1d6d260854b73ca0141a0e851180141c4dba3`。

## 验证结果

复制上游四组 Editor F4 夹具与抓帧至 `tmp/docs-artifacts/subtask_2d36b7e5/cases/`，补充场景 `.meta`；每组独立 Cook 和 Player 无头抓帧。下表值为 Editor 与 Player 均相同的 `(169,90)` RGBA，四组图像均为 320×180、全帧差异像素 0、各通道最大差 0。

| 混合与顺序 | 实测 RGBA |
| --- | --- |
| Alpha OldestFirst | (137,188,0,191) |
| Alpha YoungestFirst | (188,137,0,191) |
| Additive OldestFirst | (188,188,0,0) |
| Additive YoungestFirst | (188,188,0,0) |

均符合逐通道容差 1；Additive 保留透明目标 Alpha 0。Player 日志每组 F4 均为 2 Quad、5 色带段。Frame Debugger 的 `particle_2d_order` 按 event 和实例关联 `quad_sources`：OldestFirst 为 ordinal 0 的 3 段、Quad，再 ordinal 1 的 2 段、Quad；YoungestFirst 为 ordinal 1 的 2 段、Quad，再 ordinal 0 的 3 段、Quad。每段两个三角形，报告将三角形分别记为 Trail 实例。

新增复制夹具的蓝色不透明 Sprite，`order_in_layer` 分别为 -1 和 1，位于粒子默认层相邻顺序。探针分别为 (137,188,137,255) 和 (0,0,255,255)，两端全帧差异像素均为 0。调试报告显示 Sprite 与粒子的世界排序键分别为 `(0,-1,0,2)`、`(0,0,0,1)` 或 `(0,1,0,2)`，覆盖结果符合排序。

## 命令与限制

- `python tmp/docs-artifacts/subtask_2d36b7e5/run.py`：退出 0；逐组调用冻结 `me-cli cook <project>` 和 `me-player --project <project> --scene assets/scenes/PT2.mscene.ron --width 320 --height 180 --frames 4 --headless-capture <png> --frame-debug-capture <dir> --replay-step 4 --no-gpu-timestamps`，各进程退出 0。原 Editor 夹具及抓帧复用上游结果。
- `python tmp/docs-artifacts/subtask_2d36b7e5/sprite.py`：退出 0；分别调用冻结 CLI、Editor `--nographics --verify-particles-2d-subemitters <json> --project <project> --scene assets/scenes/PT2.mscene.ron --frames 4 --headless-capture <png>` 和上述 Player 命令，各进程退出 0。每组日志首行记录完整命令。
- 首次 Cook 提示 `SceneMetaMissing`，退出码仍为 0；补充 sidecar 后全部重跑，无该提示。Cook 日志均显示 0 纹理、0 网格。Player 加载 Cook 后工程的 RON 场景；此命令未生成场景二进制归档，不能证明归档加载路径。该项未实现本次实测，需另行做归档场景验收。
- 原始图像、场景、脚本、日志和报告位于 `tmp/docs-artifacts/subtask_2d36b7e5/`，不提交原始证据。未修改引擎代码。
