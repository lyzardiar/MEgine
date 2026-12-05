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
