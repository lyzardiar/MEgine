# subtask_bf5d317b：PT2-01～05 固定步验收

候选：`2c8ab23f6dd9ed0f4518edd4562c1b987aae4130`；Windows x86_64 MSVC Release，清单 `G:/work/github/MEgine/tmp/shared-release-candidates/2c8ab23/candidate.json`。Editor SHA-256 `dd505448fd45ed26db873883158d41e5b547038391e5999916b1db10e012deae`，Player `5713d0614d7f7f8aee012f072b656aa52c3857e564b3aa39c4953dd34106c525`，CLI `3fe00951c7a27b08acc960fa65a1d6d260854b73ca0141a0e851180141c4dba3`，本次均复核匹配。显卡 AMD Radeon RX 6800 XT，Vulkan。原始证据在 `tmp/docs-artifacts/subtask_bf5d317b/`；Scene 证据复用 `G:/work/github/MEgine/tmp/docs-artifacts/task_19172c0d/editor-ue/summary.json`。工作树 `1207e8d` 的模拟相关源码对候选无差异；单元测试不是冻结二进制运行。

| 项目 | 实测与来源 | 判定 |
|---|---|---|
| PT2-01 基础轨迹 | Scene seed 7：F0 历史空、Quad 0、段 0；F1 ord0 `(1,0)`、1、0；F2 `(1,0)(2,1)`、1、1；F3 加 `(3,2)`、1、2；F4 `(2,1)(3,2)(4,3)`、1、2。括号为完成步、X。以上为 summary 的 `checks[0].detail.frames`。Player seed 7 F0/F1/F2/F3/F4/F9 的 Quad 为 0/1/1/1/1/0；F2/F3/F4 段为 1/2/2；F0/F1/F9 日志未打印零段。F3 指定像素 RGB 依次为 `(0,0,97)`、`(0,0,135)`、`(255,255,255)`、`(0,0,0)`；F4 `(169,90)` 黑。Player 历史未输出。随机速度和 F9 历史由 `trails_tests.rs:51,72` 断言通过。 | 基础数值通过；双端历史未完全对账 |
| PT2-02 静止、等距、空间 | `trails_tests.rs:94` 断言 seed 7 静止 F1～F8 单点 `(1,0)`；阈值 2 的 F1～F4 为 `[0] [0] [0,2] [0,2]`；Local/World 检查空间矩阵及末点。该空间测试含缩放，未逐点断言规格中仅平移的世界坐标；也未输出 Quad、段与遮幅/副视图数据。 | 模拟断言通过；完整验收缺口 |
| PT2-03 死亡、复用、碰撞 | `trails_tests.rs:128` 断言 F2 ord0 `[0,1]`，F3 替换 ord1 或 ord2 `[8]`，F4 `[8,9]`；碰撞 X=1.5，F3 ord1 `[8]`；冻结在 F5 验证 `[0,1]`。没有逐帧实际 Quad/段和像素输出。 | 模拟断言通过；完整验收缺口 |
| PT2-04 三点预算 | `trails_tests.rs:196` seed 7：F1 总点/拒绝 2/0；F2 3/1、A `[0,1]`；F3 3/2、A `[1,2]` B `[0]`；F4 2/2、A 空 B `[0,3]`。两种排序及预算 1 的延迟首点有断言。Quad/实际渲染段未记录。 | 预算断言通过；渲染计数缺口 |
| PT2-04 生产边界 | 独立 Scene summary：F64 65536 点、拒绝 0；F65 65536、拒绝 1。另 `trails_tests.rs:243` 断言 F63 64512/0、F64 65536/1、F65 65536/2，验证最后点与满额滚动；`trails_tests.rs:334` 断言超过 64 配置非法。 | 通过，两组夹具出生时机不同 |
| PT2-05 播控和预热 | Scene summary 比对 F3 暂停重复提取、F4 Step、Scrub F1/F3、Restart 和 Stop 后恢复 F3；全局 Play 仅确认 Pause、Step 达 F1 和 Stop 恢复。`trails_tests.rs:265` 断言预热 3 子步、F0 历史等于逐步 F3，预算 3/拒绝 3。 | 已列断言通过；全局 Play 的 seed、历史、Quad、段逐步对账缺失 |

## 命令及结果

- `cargo test --locked -q --config 'profile.dev.package.me-vfx.codegen-units=127' -p me-vfx simulation::trails_tests -- --nocapture`：退出 0，10 通过。日志 `vfx-test.log`；日志只记录测试通过数，具体值是测试断言，不是独立输出采样。
- `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/2c8ab23/me-cli.exe cook tmp/docs-artifacts/subtask_bf5d317b/project`：退出 0，但 `cook.log` 报 `SceneMetaMissing`，Cook 输出 0 textures、0 meshes；未证实生成 Cook 场景。不能宣称 Cook 后场景通过。
- 候选 Player：`me-player.exe --project tmp/docs-artifacts/subtask_bf5d317b/project --scene assets/scenes/PT2.mscene.ron --width 320 --height 180 --frames N --headless-capture tmp/docs-artifacts/subtask_bf5d317b/player-fN.png`，N=3、4、9 均退出 0；N=0、1、2 额外使用 `--frame-debug-capture ... --replay-step N --no-gpu-timestamps` 均退出 0。场景为 RON，记录见 `player-f*.log`。N=3、4、9 首次把绘制事件索引误当固定步，退出 1，保留原日志；以上不带 frame-debug 的重试退出 0。
- 夹具源 `project/assets/scenes/PT2.mscene.ron` SHA-256 `12a96fda549555114d1bbd79260aa3fe61ec7d7783b729c20c4d73a407f95ef0`；从既有像素夹具调整单 Burst、3 点、颜色和粒子大小。`python` Pillow 读取 F3/F4 PNG 像素，退出 0。

## 缺口与风险

1. `crates/me-editor/src/headless_particles_2d/narrow/pt2.rs:191`～`209` 的全局 Play 验证只发布 F1 步号；未输出或逐步核对 seed、历史、Quad、段。需扩展无头验证并重新冻结候选。
2. `crates/me-player/src/main.rs:116`～`132` 本次明确加载 RON，Cook 日志又报告 sidecar 缺失，故本次未验证 Cook 后场景；应提供带 sidecar 和可定位的 Cook 场景产物，再逐步重测。
3. 现有定向测试多为历史和预算断言，不输出每步值、Quad 或渲染段；PT2-02/03/04 完整逐字段对账仍未满足。测试通过不能推断未断言字段通过。
