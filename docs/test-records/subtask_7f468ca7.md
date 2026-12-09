# Canvas 渐变正式 Cook 复验 · subtask_7f468ca7

结论：正式 Cook、三路帧一致性、三路独立像素真值及命中回放通过；Scene 同投影对账失败，完整 CIG 矩阵尚未验收，不能据此放行原单。业务源码未修改。

## 版本与命令

- 冻结提交 `e33fbfafbae119342aa3eb1f453bc6415e5f55e8`，Windows x64 Release，Vulkan。清单 `G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/candidate.json` SHA-256 `6ec1f1e7473110dc4aceeba50ececfd7c46c7461728fbb6ae907304174e0fe10`；执行树 HEAD `9aeff305420d25609964781a89567577ceff737d`。未重建候选。
- Editor SHA-256 `70e0911095c7fdb98730aa793a22f5b97af2918f8004518260dc4a0a456c76ed`；Player `bd3c992df4a69114b6e0aa6c508fa653e3244d3bd0c9cfbc56c697d9e590f14d`；CLI `9155a54ec730a99a70513635047675e4a7eab4ec716566eaa558a978f6bfafd3`，均与清单一致。
- `python -B scripts/replay-canvas-image-gradient.py --check-fixture` 退出 0：39 例；输入目录指纹 `0d37c358a99442d912f44d25d9584ecaa2fe6c00150935af11d0f179ed5d133e`。`python -B scripts/verify-canvas-image-linear-gradient.py --self-test` 退出 0：117 组。
- `crew-build -- python -B scripts/replay-canvas-image-gradient.py --candidate e33fbfafbae119342aa3eb1f453bc6415e5f55e8 --editor G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/me-player.exe --cli G:/work/github/MEgine/tmp/shared-release-candidates/e33fbfaf/me-cli.exe --backend Vulkan --output-root G:/work/github/MEgine/tmp/docs-artifacts/task_a7e31425/gradient --run-id formal` 退出 0：120 次调度，0 项运行失败。正式 Cook 1 次、Editor Game 源 39 次、Player 源 39 次、Player Cook 39 次、Scene 1 次、Inspector 1 次，退出码均 0。各次完整命令、退出码、事件及帧路径见 `replay-report.json` 的 runs；Cook 包目录指纹 `9140a0a2130120bb2c657bba0e5e54bbffb2c6056618c3fc8daf5e85a82cc742`，该指纹为按脚本排序文件 SHA-256 映射再散列，并非单文件哈希。
- `python -B scripts/verify-canvas-image-linear-gradient.py --manifest G:/work/github/MEgine/tmp/docs-artifacts/task_a7e31425/gradient/e33fbfa/formal/pixel-manifest.json` 退出 1，124 项中 16 项失败，均为 Scene；见下文。三条必跑路线独立真值无超限。117 对三路全帧 RGBA 逐像素对比最大差 0、差异像素 0，详见 `pairwise-results.json`。

## 事件与首差

- 三路 hit-disabled、hit-zero、hit-reverse、hit-tint-effects、hit-mask 均为 `[Top, Under, Top, Top, Under]`；hit-rectangle 为 `[Top, Top, Top, Top, Under]`；hit-clip 为 `[Top, Under, Under, Under, Under]`；hit-capture-edit 为 `[Top]`。逐路均符合期望且 Cancel 为空。逐项数据在报告 `pointer_verdict` 和各 `host.json`。
- Scene opaque 的 8 个 ROI 各有独立真值与 Editor Game 对比失败，共 16 项。首差 ROI `[8,8,4,4]`，坐标 `(8,8)` 实际 `(0,0,0,255)`，独立期望 `(240,0,99,255)`，16 像素超限，最大 RGBA 差 `[240,0,240,0]`。同位置 Editor Game 为 `(241,0,99,255)`。`scripts/replay-canvas-image-gradient.py:187` 生成的探针未提供 `scene_roi`；`scripts/verify-canvas-image-linear-gradient.py:210` 因此默认使用 Game 坐标。需定位 Scene 投影及正确 ROI 后重验，不能仅凭此判定渲染缺陷。

## 覆盖与剩余

- CIG-01：三路方向、反向、Alpha、乘法夹具及独立真值覆盖；Scene 同投影未通过。
- CIG-02：相关夹具三路回放和全帧一致性覆盖；坐标域各代表点的独立真值、几何控制组仍需完整核对。
- CIG-03：裁剪、Shadow、Outline 等脚本提供的真值覆盖；模板事件、深度、全部效果组合仍需逐项核对。
- CIG-04：8 组命中回放三路通过；捕获后的各事件计数等完整事务仍需核对原始事件。
- CIG-05：正式 Cook 和旧档等夹具三路回放覆盖；独立冻结旧基线、持久化字段及 Prefab 全部事务仍需核对。
- CIG-UE-01/02：Inspector 探针执行成功，不能代替两宽度视觉、控件可达性及全部草稿／事务验收；仍需按规范逐项审阅。Scene 与跨包定向回归亦未完成。

## 原始证据

根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_a7e31425/gradient/e33fbfa/formal/`。`replay-report.json` SHA-256 `000ca81415972e97a6589f6f66581cfe13972962cb6ae4bd58cea51996a9e4e7`；`pixel-manifest.json` `ff81b8ec7218f8a48e10ffc21e7e306629cb32c68b67ed8b447536eca3ef84c7`；`pixel-results.json`（JSON Lines）`6b1ffeaae0b0b4f35eb62556734c191dc39dd4611ed19a137bd68831e98e8652`；`pairwise-results.json` `04626640ac333af541dec412b856b0042c1a7f7f4fdba41fee28b2b09ed6aecd`。原始包、帧、日志和事件均在该目录。
