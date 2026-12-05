# task_d451ba5c：场景叠加共享 Release 验收

- 基线：`daedf70850de40e38cc535def93832d66c2848c5`，tree `6aef8a0a6da39e1c13235912fd10538235472b96`，Windows x86_64 MSVC Release；锁文件 SHA-256 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。
- 冻结清单：`G:/work/github/MEgine/tmp/shared-release-candidates/daedf70/candidate.json`，SHA-256 `313807512702efc2a27290d249f26a3e72eb2ba7fc0b7082cc42ff775483cba6`。Editor `c7114fa6864a7dccc401363d23c580e4a756f6f819e753f7f144424f7dcd26ce`；Player `4b060ea581e33e0bf9c7a90126306b45519e6e3a5996a3a41e8bb390f268f1dc`；CLI `47e2ec6b7ab6887bdd8d6447ead098a602adb39045d15fc99baadf6fbca34ea3`。
- `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli`：首次退出 1，无法替换共享 `target/release/me-player.exe`（os error 5）；队列重试退出 0。产物复制前后哈希一致。
- `python scripts/test-verify-additive-scene.py`：退出 0，4/4；模拟失败输出属于测试负例。
- `crew-build -- python scripts/verify-additive-scene.py G:/work/github/MEgine/tmp/shared-release-candidates/daedf70 --output tmp/docs-artifacts/task_d451ba5c/release`：退出 0。Editor、Player 的 A1–A5、C1、C2 旧工程与重排、C4、C5、纹理驻留均通过；Editor C6 Play/Stop 通过。Player 不适用 C6。逐端命令、退出码、报告和指纹：`tmp/docs-artifacts/task_d451ba5c/release/summary.json`。
- 打包原始叠加夹具：`crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/daedf70/me-cli.exe build tmp/docs-artifacts/task_d451ba5c/release/editor/sandbox --target windows --out tmp/docs-artifacts/task_d451ba5c/package` 退出 1，`SceneFileMissing`，该夹具故意包含缺失场景。
- 对 `package-input` 副本禁用三个故障场景后执行相同命令、输出至 `package-valid`：退出 1，Cook 扫描到故障夹具 `assets/textures/corrupt.png` 并报 image decode error。仅从正例副本移除此损坏纹理后重试。
- 第三次正例打包仍在受管队列中等待，尚未执行，排队中止（队列进程退出 1）；未形成有效包。包内 Player 与额外跨包回归尚未执行。复现：`crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/daedf70/me-cli.exe build tmp/docs-artifacts/task_d451ba5c/package-input --target windows --out tmp/docs-artifacts/task_d451ba5c/package-valid`。风险：包内运行未获验证，双端探针结果不能代替。
