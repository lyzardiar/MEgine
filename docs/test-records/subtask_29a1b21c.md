# subtask_29a1b21c：WebGPU 与 Android 渲染纹理验收

## 范围与候选
- 规格：`docs/designs/camera-render-texture.md` §3.2–3.3、§4；检查平台包、Web 采样及反馈、Android 挂起及恢复。
- 冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/candidate.json`，SHA-256 `b883ce7841e8b6d5b77d4809b3c2ab0b7b2da5cf6e5ecd4d421afb80d0fe33b4`；source commit `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`，tree `9140de3db11dbd28497a49462615ec57e614fe3f`。`git show -s --format='%H %T' a00cbf10` 退出 0，与清单一致。
- 清单仅含 Windows x64 Release 的 Editor、Player 和 CLI，不含 Web 包或 APK。候选 CLI SHA-256 `e3e8a38a49093295f3e3930aa6bbc7fe6bd147ff5d3e900a6f48eade7a7e526d`，与清单一致；不存在可报告的平台包指纹。
- 当前检出 `e2cbcdcd9e63f407b495100f2d5788d15a430c63` 与候选源码存在差异；夹具生成脚本及资产 `git diff --quiet a00cbf1 HEAD -- scripts/generate-camera-render-texture-fixtures.py assets/camera-render-texture` 退出 0。生成器创建 S1-A 临时工程退出 0；以下指定当前检出为引擎目录的构建仅作工具链门禁诊断，不能作为候选源码编译结果。

## 实测
- Windows 主机，Rust 已安装 `wasm32-unknown-unknown`、`aarch64-linux-android`、`x86_64-linux-android`；Edge 路径 `C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe` 存在。PATH 未发现 wasm-bindgen。
- `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-cli.exe build tmp/docs-artifacts/testing-batches/camera-render-texture/subtask_29a1b21c-s1 --target web-wasm --release --out tmp/docs-artifacts/subtask_29a1b21c/web`：默认环境退出 1，`EngineWorkspaceNotFound`。设置 `ME_ENGINE_ROOT` 为当前检出再运行退出 4，`WasmBindgenCliMissing`，提示安装 `wasm-bindgen-cli 0.2.130`。未产生正式包，未执行浏览器加载、采样及反馈像素验证。
- Unity SDK `F:/unity_official/Client/2022.3.62f3c1/Editor/Data/PlaybackEngines/AndroidPlayer/SDK` 存在 platform-tools、NDK、platforms/android-35、build-tools；`adb devices -l` 退出 0，无已连接设备。设置 `ME_ENGINE_ROOT` 为当前检出、`ANDROID_HOME` 为上述 SDK、`JAVA_HOME` 为同级 `OpenJDK`，运行 `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-cli.exe build tmp/docs-artifacts/testing-batches/camera-render-texture/subtask_29a1b21c-s1 --target android-apk --release --out tmp/docs-artifacts/subtask_29a1b21c/android`，退出 4，`AndroidJdkTooOld`：Java 11.0.14.1，要求完整 JDK 17–21。未生成 APK，未执行包索引核对、安装或渲染纹理运行验收。
- 默认 AVD `Medium_Phone_API_37.0` 使用 `emulator -avd Medium_Phone_API_37.0 -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -port 5566 -no-metrics` 退出 1，缺 system image。使用既有 `ANDROID_AVD_HOME=G:/work/github/MEgine/tmp/an79-avd`、上述 `ANDROID_SDK_ROOT`，启动 `emulator -avd MEgine_AnimQA_79a0539 -no-window -no-audio -no-boot-anim -no-snapshot -read-only -gpu swiftshader_indirect -port 5566 -no-metrics`，`adb -s emulator-5566 shell getprop sys.boot_completed` 返回 `1`，设备为 `sdk_gphone16k_x86_64`；检查后已关闭。模拟器可运行不等于 APK 或生命周期通过。

## 判定与待补
WebGPU 包及运行、Android 包及运行均未通过验收：未验证 Web 采样及自环截断、Android 后台驻留 0 B、恢复槽位与运行尺寸、恢复首帧无黑块。需提供可用 wasm-bindgen 0.2.130、JDK 17–21 和冻结源码对应构建环境，受管队列生成同指纹平台包后，在无头 Edge 和已验证可启动的后台模拟器执行并记录包哈希与像素/驻留回执。无业务文件修改。
