# task_d77c1f64 渲染纹理共享候选验收

- 源码 `3ab8d0f9cf16927d1b8b322234a75e7ce20c273e`，包含前置 `5ff63c2`、`cbac1b5`、`068f1a3`。候选 `G:/work/github/MEgine/tmp/shared-release-candidates/3ab8d0f/candidate.json`，SHA-256 `4ccb7501f0c7ba224d474935331ddca26eaaf96387080ec6ec7a1b7ef806c0ff`。
- Windows x64 Release，`cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，退出 0。Editor `ab7fc3451900fa45db25217904de3142885ae0b3efd47864af6d671157d1ed40`；Player `0d301997fd99a63d99c905fb448e055fbba2e48f939faa7d449cba8dbca14160`；CLI `08828b9a1378312b026e7c95a9431ec1a84f9210fd963a4eb534fddac03c5752`。构建日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_d77c1f64-build.log`。
- `python scripts/check-arch.py` 退出 0，45 项警告；`npm run check:asset-meta` 退出 0，119 个资产，缺失、未暂存、错误均 0。
- `me-editor.exe --nographics --verify-camera-render-texture tmp/docs-artifacts/testing-batches/camera-render-texture/run-d77c1f64/editor` 退出 1。原始日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_d77c1f64/editor.log` SHA-256 `643a2ef24ee289b4e6d7cff63984b765c31b59653e7ec06295945c9267e571a2`；作者报告同目录 `authoring-report.json` SHA-256 `c20c59d70a3b94b722c6f9e54d20786343f8462af1ba5f577f878e399cde9f7b`。

## 逐项结果

- CRTU-01：架构、资产门禁通过；零空闲显存未独立核验。
- CRTU-02：作者入口通过 7 组中的资产断言，配对、尺寸拦截与 Apply 有报告；不代表所有交互均已实测。
- CRTU-03：作者绑定事务通过；S1-A 两档分辨率各 40,000 像素污染为 0。
- CRTU-04：竞争提示与 pixel perfect 作者断言通过，S1-A 生命周期内竞争探针通过。
- CRTU-05：作者保留切片与撤销重做通过；两档 Sprite-Restore 三帧及恢复字节一致通过。
- CRTU-06：失败，两档 S1-B 的 P1-06/07/11 实际均 `[10,60,30]`，期望分别 `[15,25,45]`、`[15,25,45]`、`[240,110,30]`。
- CRTU-07：两档 S2-1 五帧各一次去重告警、WGPU 验证作用域无错误及 Frame Debugger 断言通过；S2-2 恢复失败，P2-05 实际黑色，期望白色。
- CRTU-08：失败，两档 S2-3 清屏四个探针不符；S2-4 的 P2-05 仍黑色。
- CRTU-09：作者错误边框断言通过；两档 Editor S2-5 棋盘格四探针不符。独立 Player `--project <S2-5生成工程> --frames 2 --width 1280 --height 720 --headless-capture <png>` 退出 1，MissingRenderTexture，未生成 PNG。
- CRTU-10：作者事务与 Play 写盘阻断断言通过；S1-Stop 两档在 Resize 前置像素失败，Stop 首帧未覆盖。S1-A 的 Play/Stop 生命周期断言通过。
- CRTU-11：两档 S2-1 Frame Debugger 断言通过；作者几何报告三种窗口各 24 控件，200 px Inspector，裁切、重叠均 0。
- CRTU-12：失败／未完成：独立 Player 六状态两分辨率 12 次退出均 0；仅 S1-A 和 S2-1 共四对有 Editor 成功抓帧，四对 MAE_RGB=0、MaxChannelDiff=0；其余八对 Editor 像素断言提前失败，无法计算，不能声明通过。

## 待修与限制

- 复现：先用冻结 Editor 在仓库根目录运行上列命令。修复 Resize、解绑、空闲和缺失目标的渲染／探针路径后重跑完整矩阵；确认实时变更在正确帧生效。失败点与实际输出见日志，涉及合入候选 `3ab8d0f` 和运行线 `5ff63c2`。
- 旧 RON/BIN 定向 `cargo test --locked --offline -q -p me-scene render_texture -- --nocapture` 及缺失目标 `crew-build -- me-cli.exe build <S2-5工程> --target windows --out <目录>` 排队后取消，未执行；构建闭包正负向、WebGPU 与 Android 真机未验证。禁止将这些记为通过。
- 临时沙盒 `tmp/docs-artifacts/testing-batches/camera-render-texture/run-d77c1f64/` 含工程和 PNG。自动审批两次拒绝递归删除该明确路径，清理未完成；无 docs 快照提交。

## 98757a0 返工复核（保留上述 3ab8d0f 失败回执）

- 复用 `G:/work/github/MEgine/tmp/shared-release-candidates/98757a0/task_eb874c17/candidate.json`，其 SHA-256 为 `1e5a24b8559d143516456dea8ee3b787549b4099a4a7026cbd3664de1e5e2505`；源码 `98757a0cc26f7069bbdc9a7b5f658ddc234dadd3` 是本次 HEAD `c1767a02b2bcdf2a71695e8c9326cb3c28a75924` 的祖先。构建 Windows x64 Release、locked/offline，构建退出 0。复核三份文件 SHA-256：Editor `b9899cafedbc5abcb38485c1337d125faa44999d4925eea93b803f59afa87996`，Player `02b01efaf5f7c04fc8364d7199c46e410db99378dc7f7f9524bf913e4815d516`，CLI `7d0183264d2c56d9aa58cd1b6528cc724879bc088b85694cfab1c0239a0b9d18`，均与清单一致；没有重复构建 Release。
- 证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/98757a0/published/`。引用其 `camera-render-texture.command.json` 的冻结 Editor `--nographics --verify-camera-render-texture <out>`，退出 0；日志 SHA-256 `3f7d047279aa1ac38635aa839f2b293c59dd4e62d74a95b95d94e54916ee42ee`。各 Player 命令和退出码见对应目录及 `rt-player-results.json`，后者 SHA-256 `0e51e926a17194cfeed43ac5accae412dd1f799b856350965286b72f77fb6cc4`。
- CRTU-01：资产作者检查有回执；未引用资产扫描后实际 GPU 显存 `0 B` 和槽位 `0` 缺少测量，未通过完整验收。
- CRTU-02～05：作者报告 `camera-render-texture/authoring-report.json` 记录创建与尺寸拦截、绑定事务、竞争提示、切片撤销重做；两档 Sprite-Restore 各三帧恢复字节一致。CRTU-03 两档 S1-A 隔离像素断言包含在运行矩阵中。
- CRTU-06：两档 S1-B 的像素与生命周期断言通过。
- CRTU-07：两档 S2-1 各五帧一次告警，S2-2 恢复像素断言通过；运行入口含 WGPU validation 和 Frame Debugger 断言。
- CRTU-08：两档 S2-3 空闲透明和 S2-4 恢复像素断言通过。
- CRTU-09：两档 Editor S2-5 断言通过；独立 Player 两档均退出 1 且无 PNG，符合负向预期。
- CRTU-10：两档 Stop 首帧像素断言通过，日志记录 `scene_dirty=false` 和作者尺寸 256×256；作者报告记录 Play 写盘及事务阻断。
- CRTU-11：运行入口 Frame Debugger 断言通过；作者报告含窄栏几何检查。CRTU-12：六合法状态×两分辨率共 12 对全画幅均 MAE_RGB=0、MaxChannelDiff=0，低于 0.50／2 阈值；`rt-image-comparison.exit` 为 0，报告 SHA-256 `b71b9506430e17bf22e3b0509c081ed2563d281845e362e6696b0e1a49657474`。注意同目录全功能 `comparator.exit` 为 1，不能将其视为全批通过。
- 旧 RON/BIN：上游 `docs/test-records/task_b42ec80f.md` 记载固定 v57 两种档案经公开加载入口通过；本次 `cargo test --locked --offline -q -p me-scene render_texture -- --nocapture` 已提交受管队列，未取得本次完成回执，不计本次通过。
- 构建闭包：上游同一记录的定向单测报告 Windows、WebGPU 测试绑定包、Android payload 的引用和未引用资产及损坏引用检查通过；非本次冻结 CLI 的端到端实测。本次 `cargo test --locked --offline -q -p me-cli --bin me-cli render_texture` 等候受管队列未完成，取消退出 1；正负向闭包本轮未补齐。`git diff --stat 98757a0 HEAD -- crates/me-scene crates/me-cli crates/me-asset Cargo.lock` 无差异，但不能替代候选 CLI 端到端回执。
- WebGPU：未执行真实浏览器／WebGPU 平台运行及正式包验证；上游仅有测试绑定包。Android：未执行 APK 安装、设备挂起／恢复和首帧实测；Windows 上的模拟断言不代表 Android 实测。两项均未计通过。
- 后续：补测 CRTU-01 的未引用资产驻留字节及槽位、候选 CLI 正负向闭包和旧档；补齐 WebGPU、Android 平台状态后再决定是否放行 `task_e0a87178`。独立测试记录以外无业务源码修改。

## a00cbf1 获批候选补验汇总

- 按统筹指定复用 Windows x64 MSVC Release `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`；本轮未重复构建。清单 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/candidate.json` SHA-256 `b883ce7841e8b6d5b77d4809b3c2ab0b7b2da5cf6e5ecd4d421afb80d0fe33b4`，Editor、Player、CLI 实物 SHA-256 分别为 `fb5ee70bbca45d143bc2c8e0ea2cd2fc789049a3b10f75f43e270b4ee8363288`、`49e7710bb0c830f13fa9401a0706f8f526ea59bf0000b86f43e8dadeebe464ca`、`e3e8a38a49093295f3e3930aa6bbc7fe6bd147ff5d3e900a6f48eade7a7e526d`，与清单一致。当前 HEAD `573096b3204a5aca2d5d25bdb5bc0108518796bf` 与候选源码及锁文件已变化；本结果仅针对明确签收的 a00cbf1，不宣称覆盖当前主干。
- CRTU-02～10、12：复核 `docs/test-records/subtask_438873fd.md`，该候选 Editor 无头复跑退出 0；原报告 12 对全画幅 MAE_RGB 和最大通道差均为 0，阈值分别为 0.50 和 2；Stop 首帧、Sprite 恢复、非法目标 Player 非零退出且无 PNG 均有同候选回执。原图及比较脚本已清理，不能独立重新计算；原报告 `G:/work/github/MEgine/tmp/docs-artifacts/task_8991cd35/a00cbf1/render-texture/reports/compare.json` SHA-256 `f7e30778e6659cf6d2f973d70b76890949273a29d3355aefed1f4b1bf2a6cd44`。CRTU-11 合法步回放通过，非法 Frame Debugger 步号缺独立实测回执。
- CRTU-01 未通过完整验收：候选探针未输出未引用 RT 的实际驻留字节和槽位总数，正对照只显示 256×256、slot 5，无字节读数。需补测扫描前后 0 B／0 槽及同环境正对照；定位 `crates/me-render/src/render_texture.rs:43`、`crates/me-render/src/render_texture/pool.rs:53`。详见 `docs/test-records/subtask_50e7b6be.md`。
- 旧档：同候选 Player 对固定 v57 RON 和 BIN 的无头抓帧均退出 0，输出图哈希相同；但 Sprite 源缺失而显示棋盘格，不能签收原 Sprite 显示或主相机角色。完整命令与输入指纹见 `docs/test-records/subtask_50e7b6be.md`。
- CLI 闭包：同候选九项构建由 `crew-build -- python tmp/docs-artifacts/testing-batches/camera-render-texture/subtask_c1f7dc8d/batch.py` 执行。Windows 正向退出 0，引用描述符及侧车字节一致，未引用资产及侧车未入包；三个目标的缺失／损坏引用均退出 3。Cook 有无 RT 的缓存差分一致。Web 和 Android 正向分别退出 4，未生成包及索引；详见 `docs/test-records/subtask_c1f7dc8d.md`、`G:/work/github/MEgine/tmp/docs-artifacts/subtask_c1f7dc8d/results.json`（SHA-256 `1dc87ae7311fb9a130820fc88a64350f778002ca8a7d79a22cde95c1748b3988`）。
- WebGPU 与 Android：配置引擎目录的 Web 构建诊断退出 4，缺 `wasm-bindgen-cli 0.2.130`；配置现有 SDK 的 Android 构建诊断退出 4，现有 Java 11，要求 JDK 17–21。诊断引擎目录是当时工作树，不等同候选源码；未产出平台包，浏览器采样、自环、APK 索引和后台挂起／恢复首帧均未执行。后台 Android 模拟器曾成功启动，不能替代 APK 验收。命令与环境详见 `docs/test-records/subtask_29a1b21c.md`。
- 判定：缺少空闲资源实测、完整旧档行为、非法步号及两平台正向包和运行证据，本轮不放行 `task_e0a87178`；交制作人安排修复探针、补齐构建环境并复验。保留此前 3ab8d0f 失败记录。
- 本次重新提交 `cargo test --locked --offline -p me-scene render_texture_v57_ron_and_bin_use_public_loaders -q --lib`；受管队列等待超过 4 分钟仍未启动测试，取消后退出 1，无测试结果。需队列可用时重跑；即使源码测试通过，也不能替代候选运行时旧 Sprite 与主相机观测。

## 30f0c9b 修复合入后 Release 构建回执

- 重新获取 `origin/rewrite/v2`，主干为 `30f0c9b1fcad1f75f97591a46b7e32b4d87978fb`；`git merge-base --is-ancestor f1732974f595c1a0a3ed3361e9c61aa3fbd7ad3a origin/rewrite/v2` 退出 0。工作树 `130365afd2bed06223c95bf40a04d92e120b341e` 相对该主干仅有本任务及子单 5 个验收文档差异，源码及锁文件一致。未发现主干 SHA 对应共享清单，未复用其他 SHA 的二进制。
- 修复单 `docs/test-records/task_50e90d26.md` 定向开发构建回执：池扫描前后均 0 B / 0 槽，活动正对照 524288 B / 1 槽；合法步 0 生成附件，非法步 5 报范围错误且无文件。复算 `G:/work/github/MEgine/tmp/docs-artifacts/task_50e90d26/probe/pool-usage.json` SHA-256 `f1e50d86e9a348f0edabeed5c38c203ddcb5c82f21743e98d7fe80a4b849f25f`，`replay-steps.json` SHA-256 `5894681a61c0b07a5c92c80edf3b4beab59cd5b20ca52bb0361efacd63063061`，均一致；这不是冻结 Release 验收。
- 使用共享 target 和受管 cargo 执行 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，退出 1：`crates/me-scene/src/edge_collider_2d_probe/archive.rs:2:110: error[E0432]: unresolved import crate::format::SCENE_BIN_MAGIC`。`crates/me-scene/src/format.rs:122` 将该导出限制为 `#[cfg(test)]`，但 `crates/me-scene/src/lib.rs:68` 的探针模块在正常构建中启用，导致非测试构建无法导入。请修复主干后重跑同命令；不得将旧产物作为本轮候选。
- 三端候选、指纹及本轮 12 对画面、Stop、旧档、空闲池、构建闭包、WebGPU 和 Android 均未产生新实测结果；保留上文 3ab8d0f 失败及 a00cbf1 历史回执。`task_e0a87178` 暂不放行。

## ba47efd 指定候选复验（本轮）

- 结论：Windows 运行像素、资源池、Frame Debugger 和构建闭包通过；WebGPU／Android 正向包与平台运行未通过验收，旧档主相机角色及 Sprite 实际画面尚缺独立观测。CRTU 全项暂不签收，不放行 task_e0a87178 或 task_2880787f；后者的虚拟列表专项放行不由本记录撤销。保留上文 3ab8d0f 失败回执。
- 复用 `G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/candidate.json`，SHA-256 `5829f16c2fa927fb98af4420eb492a02c029ea30228e438bd1f99b14c325d892`；源码 `ba47efd9950393fcdb83a636749be2db49aec15b`，与本地 `origin/rewrite/v2` 一致，含 f173297、07851ac；引用 e7c3eef 记录的 Release x86_64-pc-windows-msvc、locked、offline 构建退出 0。复算 Editor `22b9a074e53d7c8227ea8eeca2a777453d4e8731baa28db7159d1ad825b5e61e`、Player `712983f11b55aad31968ccece1b1a92d0e603c4351c37786ee5f89fc9990a331`、CLI `22e5160138defd334f6641fa8f6b7d84a582c68d17dd72b619461e1fff6e36e5` 均与清单一致；未重编 Release。
- 证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_d77c1f64/ba47efd/`。`me-editor.exe --nographics --verify-camera-render-texture <证据根>` 退出 0；`editor.log` SHA-256 `c57589fc6c2aeda2a35a4c3c5bd0a9c41203a4cf6f1136da6fafcd8e3e3f8549`。作者报告 `authoring-report.json`；双尺寸像素和生命周期、Stop 首帧、Sprite-Restore、WGPU 及回环断言均通过。
- CRTU-01：`me-editor.exe --nographics --verify-camera-render-texture-runtime . Pool-And-Replay 1280 720 <证据根>/pool` 退出 0；Vulkan / AMD Radeon RX 6800 XT，`pool/pool-usage.json` 实测扫描前后 0 B／0 槽，绑定正对照 524288 B／1 槽。
- CRTU-02～05：同候选作者报告的创建、绑定、竞争、切片事务断言及运行隔离、Sprite 恢复通过；CRTU-06～08：双尺寸 Resize、回环五帧一次告警、透明空闲及恢复断言通过。CRTU-09：双尺寸 Editor 缺失目标断言通过，独立 Player 均退出 1 且无 PNG。CRTU-10：两档 Stop 首帧及作者尺寸恢复断言通过。CRTU-11：合法附件生成，越界步 5（有效 0..4）报错且不生成非法附件，见 `pool/replay-steps.json`；运行矩阵另有两档回放回执。
- CRTU-12：`python <证据根>/player-check.py` 生成六状态各两档夹具并使用同候选 Player 离屏抓帧，12 次退出 0，逐像素比较均 MAE_RGB=0、MaxChannelDiff=0（门槛 ≤0.50／≤2）；`player-results.json` SHA-256 `6a43b8aa431e0752f81c903c54f920a1f4c8136353790d84aaa8576e9a752e0b`。最初输出目录不在生成器许可路径，七组生成均退出 1；改至仓库 `tmp/docs-artifacts/testing-batches/camera-render-texture/task_d77c1f64-ba47efd` 后成功。
- 旧档：`cargo test --locked --offline -q -p me-scene render_texture_v57_ron_and_bin_use_public_loaders --lib` 退出 0，1 passed；当前工作树与 ba47efd 的 `crates/me-scene` 无差异。测试经公开 RON/BIN 加载比较归档、恢复 Camera3D 和 Sprite 字段以及保存字段省略；没有断言主相机角色或旧 Sprite 实际画面，因此这两项仍未完成。
- CLI：`crew-build -- python <证据根>/build-check.py` 退出 0，九项结果见 `build/results.json` 和各日志；Windows 正向退出 0，MiniMap 描述符和侧车分别与输入 SHA-256 `88945e6b025658bb7f1e482f55ff51650e7aeec3f68a7626c381e82d98d96b46`、`5fd9e69cad237a3b391d9fa06f1623129b1e2c1b873ee66c5c2f30e27b94be90` 一致，未引用 Mirror 及侧车计数 0。缺失和损坏引用在 windows、web-wasm、android-apk 六次均退出 3。
- WebGPU 正向退出 4，`WasmBindgenCliMissing`，要求 wasm-bindgen-cli 0.2.130；Android 正向退出 4，`AndroidJdkMissing`，要求 JDK 17～21。两者均无包，manifest／APK 索引、WebGPU 采样及反馈、Android 挂起恢复首帧未执行；不以 Windows 结果替代。修复工具链后重跑 `build-check.py` 相应正向目标及平台无头用例。

## 续验：平台签收与候选可用性复核（2026-12-09）

- 结论：CRTU 全项未签收。保留上面的 ba47efd Windows 实测结论及 3ab8d0f 失败回执；旧 v57 RON／BIN 的主相机角色和 Sprite 实际画面仍未验证，不放行 task_e0a87178 和本单要求的 task_2880787f 共享 Editor。
- `git ls-remote origin refs/heads/rewrite/v2` 退出 0，远端为 `a9f81ac0e208127e0d6a8124d5e08c74c24f3b48`；本地 `origin/rewrite/v2` 为 `52217f2537621d2e0ae0374b9f1fb71352c69ee9`。`git merge-base --is-ancestor ba47efd origin/rewrite/v2` 退出 0。候选与当前主干输入已变化，历史结论只归属原候选。
- `Test-Path G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/candidate.json`、`Test-Path G:/work/github/MEgine/tmp/docs-artifacts/task_d77c1f64/ba47efd` 和 `Test-Path G:/work/github/MEgine/tmp/docs-artifacts/task_e42e9571` 均为 False。当前共享目录有 b92cd5b、c2d6a7e 等，但不具备指定 ba47efd 的二进制指纹；本轮无法复算指定清单和程序，也无法复跑旧档画面。没有用其他候选冒充指定版本。
- 引用已签收 `cdfe0a9:docs/test-records/task_e42e9571.md`：WebGPU 发布及 Edge 属于 f6cff84，发布 WASM SHA-256 `13f6fde75fdb682ec5634c4dd6e7f90d31beea8066867ba646ba0b9f2f3d2cdb`；两档 8 状态 32 项像素通过、GPU 错误 0，回执 SHA-256 `cc1aea080cf3c9f1114b749b5b3c7c6178aa1b5f7b79aaa99dd05b2ed1fb665c`。首轮反馈夹具失败及修正仍保留在该分片。
- Android 发布及 x86_64 原包采样恢复属于 ba47efd，APK SHA-256 `9ac69704347e8f87cd569ea704a8b6a51777845dc9ad4ec91b84ef9001fa950f`；恢复首帧读回属于独立探针 APK `7251fa939c6b41bd2f39d41514422b76973f659d197717918cbce988f501a98c`，池记账属于另一独立探针 APK `0981878ecc446a1d76fcf2cee0654ba238c7f1a9fe77060019f4d9070f06a759`。不得将探针结果称为原包首帧观测。各平台证据为历史签收记录，本轮原始文件不可复核。
- 旧档缺口定位 `crates/me-scene/src/format/legacy/v57/tests.rs:2`：已有加载测试未给出主相机角色和 Sprite 实际画面断言。恢复指定 ba47efd 三端和原始证据后，应为固定 RON／BIN 配置有效 Sprite 资产并用同一 Player 离屏采集与对照主相机角色和像素，再交同一 Editor 给下游。需要重新冻结时由统筹指定同批候选并重测受影响项。

## b92cd5b 续验（2026-12-09）

- 判定：尚不能签收全部 CRTU，也不放行本单依赖的作者走查。b92cd5b 的 12 对 Editor／Player 全画幅及 Windows 正负构建闭包未复跑；ba47efd 历史回执不能视为同指纹结果。保留本记录所有历史失败与通过回执。
- 冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/candidate.json` SHA-256 `eeb93b9c42cac864e6369cb7e4d270105fead3375dd64a0f04858348b8d2152d`；源码 `b92cd5bde59582c1f841d37da39958a226a47222`，Windows x64 MSVC Release。复算 Editor `dbc26b11b004fa14e3aacd0a7d53e28d215f9ddbc525f93aeb9dd8b3a77fa380`、Player `ee6e587b8f61b60a1cb8dcee1a622e3c8640b5ea4bdfe3bc125427e652caf9b2`、CLI `49c95c9b8bc1738512c4ccfdefb26e7bcf2933ac01d3d1765ef06d1e0ee774d7` 均匹配。未重复构建 Release。当前 HEAD `4b1273c40332bfc4296e25b1ac09f9561be6273c`，本地远端跟踪主干 `d8c5f6444636b377a69feddd89c6b975797d6bd2`，与候选不同；本轮按制作人指定 b92cd5b 取证。
- `me-editor.exe --nographics --verify-camera-render-texture tmp/docs-artifacts/task_d77c1f64-b92/editor` 退出 0。作者与运行内置断言通过，含双尺寸、Stop、Sprite 恢复及 S2 状态；日志 `tmp/docs-artifacts/task_d77c1f64-b92/editor.log` SHA-256 `8c6436b762d92f76b2ce47fd0fc3d2971254487f526f03c2cf399d0ff26c3bd8`。不代表独立 Player 双端比较通过。
- `me-editor.exe --nographics --verify-camera-render-texture-runtime . Pool-And-Replay 1280 720 tmp/docs-artifacts/task_d77c1f64-b92/pool` 退出 0。Vulkan，AMD RX 6800 XT；扫描前后各 0 B／0 槽，绑定 524288 B／1 槽；合法步 0 生成附件，越界步 5 报有效范围 0..=4 且无非法附件。`pool-usage.json` SHA-256 `f1e50d86e9a348f0edabeed5c38c203ddcb5c82f21743e98d7fe80a4b849f25f`，`replay-steps.json` SHA-256 `5894681a61c0b07a5c92c80edf3b4beab59cd5b20ca52bb0361efacd63063061`。
- 固定 v57 RON／BIN 输入 SHA-256 分别为 `b0021179f102f8e94ba34823b5a7e99389a326d64d1c0f4b13284c4725b1df88`、`0fb6a5c7aae05d9922e9aac3533e9299e50f7ac360a23342ac5d0785d49e5e9f`。复制原字节并分别使用冻结 Player `--project <raw-project> --scene legacy.mscene.<ron|bin> --frames 0 --width 128 --height 96 --headless-capture <png> --frame-debug-capture <dir> --particles-3d-report <json>`，两次退出 0，主屏相机 ID 1，原帧哈希均 `7c59d00e29bca65e1d792af4f7fa4fbd3d6268dddc3046c2484f5fd3dedc0a60`。原始夹具无 Canvas 根和 Sprite 资产，原帧只证明主屏清屏。
- 独立生产渲染探针：`cargo test --locked --offline -q -p me-player --bin me-player --message-format=short -- tests::render_texture_v57::render_texture_v57_player_offscreen --ignored --exact --nocapture` 退出 0，1 通过。探针在正式加载后补 Canvas 根及切片映射资产；两格式均为主屏 ID 1、切片 7、9 四边形、10／10 像素通过、RT 0 B／0 槽。`tmp/docs-artifacts/task_4b006823/v57-report.json` SHA-256 `f3d9ee733dc04b3533816bec128d79c35e5e7f1fa787e1b5d0bb7e9ec8098045`；两个原帧 SHA-256 均 `922fed850d0eba1d2839894b021d7ceafd83cfda998b9a04fb6bdffc69a91d00`。此探针以当前 HEAD 测试构建，不是冻结 Player；探针文件与 b92cd5b 无差异，但其依赖源码存在后续变化。
- 历史平台实测按 `docs/test-records/task_e42e9571.md` 引用：WebGPU 发布及 Edge 32 点反馈恢复属 f6cff84；Android 发布、API 36 x86_64 原包采样恢复属 ba47efd；恢复首帧和池记账属独立探针 APK。Windows 正向及三平台六负向闭包属 ba47efd。各原始共享目录本机当前不存在，未能重新计算历史文件指纹；不得归属 b92cd5b。
- 待补：针对 b92cd5b 复跑 12 对全画幅及 Windows 正负向闭包；按结果决定下游放行。当前实测无业务源码改动，产物在本工作树 `tmp/docs-artifacts/`。

## b92cd5b 双端矩阵及 Windows 闭包补验（2026-12-09）

- 判定：本单指定的 Windows 补验通过；供 task_e0a87178、task_2880787f 使用同一冻结 Editor。结论绑定 b92cd5b，不代表当前主干 abceca0b 或其他候选的重新验收。沿用上节资源池、作者、Stop、合法及非法步号和旧档证据，并保留历史失败回执。旧档 Sprite 九宫格画面来自独立测试构建且在加载后补充 Canvas 根及映射资产；冻结 Player 旧档原帧仅证实主屏角色及清屏，不能将独立探针称为冻结 Player 原生截图。
- 冻结清单及三端重新计算 SHA-256 与上节一致。运行 `python tmp/docs-artifacts/rt-matrix.py`，退出 0；使用上节同候选 Editor 运行矩阵原帧和冻结 Player 对 S1-A、S1-B、S2-1～S2-4 在 1280×720、1024×768 全画幅比较，12 对每对 MAE_RGB=0、MaxChannelDiff=0，均满足 ≤0.50／≤2；Player 12 次退出 0。S2-5 两档 Player 均退出 1 且无 PNG。逐项实参、指标、日志与原帧在 `tmp/docs-artifacts/testing-batches/camera-render-texture/task_d77c1f64-b92-new/`，`results.json` SHA-256 `c6c7d67997494a678b5e4f334bb483cc838ad6db4694fb93c25ab96d36f9bdc1`。对账脚本 SHA-256 `4f825235d282e7baa26b265f24d71176d1e40419ddd9d8b3365ce2d0be6fa2d3`。
- Windows 闭包：`crew-build -- python tmp/docs-artifacts/rt-build-check.py` 退出 0；调用冻结 CLI `build <valid|missing|corrupt> --target windows --out <独立目录>`，三项退出码依次 0、3、3。正向包 MiniMap 描述符及 .meta 各 1 份且与输入逐字节一致，未引用 Mirror 描述符及 .meta 均为 0 份。逐项实参及日志在 `G:/work/github/MEgine/tmp/docs-artifacts/rt-b92/`，`build-results.json` SHA-256 `18cb255bedb996eac72b6b2e1af286e64386a5429474719df33b6a31e7d7353f`；脚本 SHA-256 `e7946ab201835281309dcdd01d056ec4167c9ac73f57d24bcc0e750cb0dbcfda`。首次脚本复制 Player 缓存时因 Windows 路径过长退出 1，未执行 CLI；更换短路径并排除 Library 后得到上述结果。
- WebGPU 沿用 f6cff84 的发布包及 Edge 32 项像素回执；Android 原包发布及 x86_64 采样恢复沿用 ba47efd，恢复首帧与池记账分别来自独立探针 APK。指纹及原始证据可用性见上节和 `docs/test-records/task_e42e9571.md`；不归属 b92cd5b。
