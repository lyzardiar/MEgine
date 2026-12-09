# subtask_c1f7dc8d：渲染纹理 CLI 构建闭包阶段记录

候选 `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`，冻结 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-cli.exe` SHA-256 `e3e8a38a49093295f3e3930aa6bbc7fe6bd147ff5d3e900a6f48eade7a7e526d`；实测 `Get-FileHash` 一致。范围为设计 `docs/designs/camera-render-texture.md` §3.3，不含平台运行。

临时目录 `tmp/docs-artifacts/testing-batches/camera-render-texture/subtask_c1f7dc8d/`：使用 `python scripts/generate-camera-render-texture-fixtures.py --project <目录>/valid --state S1-A` 创建独立工程（退出 0），引用 MiniMap256，Mirror128 未引用。复制为 missing（删除引用描述符）和 corrupt（将引用描述符宽度改为 0），脚本和工程均为轻量临时证据。

- 冻结 CLI `cook <目录>/valid` 退出 0，报告 4 textures、0 meshes；`Library/Cache` 有 4 个哈希命名 `.mcook`，其与 RT 纹素的独立对应关系尚未验证，不能据此签收无 RT 纹素。
- 冻结 CLI `cook <目录>/corrupt` 退出 1，报告 `RenderTexturePreflightFailed: ... InvalidRenderTextureSize: 0x256`。规格的退出码 3 是 build 的要求，不能用 Cook 结果代替。
- PATH 中未发现 `java`、`gradle`、`adb`、`wasm-bindgen`；`ANDROID_HOME`、`ANDROID_SDK_ROOT`、`ANDROID_NDK_HOME`、`JAVA_HOME` 未设置；`rustup target list --installed` 包含 `wasm32-unknown-unknown`、`aarch64-linux-android`、`x86_64-linux-android`。仅代表当前 PATH／环境，不能认定工具链一定缺失。
- `crew-build -- <冻结 CLI> cook <目录>/valid` 排队约 8 分钟仍未启动 CLI，队列当时正在执行其他 cargo 任务；已取消本单排队进程。没有构建退出码，也未生成包。未执行 Windows、web-wasm、android-apk 正向和 missing／corrupt 负向 build，未检查文件逐字节、死资产剔除、Web manifest blake3 或 APK asset-index。

后续复现：对 `valid`、`missing`、`corrupt` 分别执行 `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-cli.exe build <工程绝对路径> --target <windows|web-wasm|android-apk> --out <独立输出绝对路径>`；逐项记录退出码，正向校验 RT 及 .meta 与源文件逐字节一致、Mirror 及侧车不存在，检查 Web manifest blake3 和 APK `assets/mengine/asset-index.ron`，负向检查退出 3。验证 Cook 缓存内容或做有／无 RT 的差分，完成后清理生成的大包。本轮没有修改产品代码。


## 返工补验：三平台构建与 Cook 差分

冻结候选 CLI 指纹再次核对一致。对比同一工程有／无两个 RT 描述符及侧车的 Cook：两次均退出 0，各有 4 个 `.mcook`，文件名和内容 SHA-256 全部相同；本夹具未产生 RT 纹素缓存。

通过 `crew-build -- python tmp/docs-artifacts/testing-batches/camera-render-texture/subtask_c1f7dc8d/batch.py` 在单次受管队列中串行执行九项独立构建；共享短路径证据目录 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_c1f7dc8d/` 包含 `batch.py`、`results.json`、逐项日志、三个工程和 `windows-check.json`。各子命令形式：`<冻结 CLI> build <证据目录>/<valid|missing|corrupt> --target <windows|web-wasm|android-apk> --out <独立输出>`。

| 输入 | windows | web-wasm | android-apk |
| --- | --- | --- | --- |
| valid | 0 | 4 EngineWorkspaceNotFound | 4 AndroidJdkMissing |
| missing | 3 MissingRenderTexture | 3 MissingRenderTexture | 3 MissingRenderTexture |
| corrupt | 3 InvalidRenderTextureSize | 3 InvalidRenderTextureSize | 3 InvalidRenderTextureSize |

Windows 正向包中 `MiniMap256.rendertexture.ron` 和 `.meta` 与源文件逐字节一致（分别 SHA-256 `88945e6b025658bb7f1e482f55ff51650e7aeec3f68a7626c381e82d98d96b46`、`5fd9e69cad237a3b391d9fa06f1623129b1e2c1b873ee66c5c2f30e27b94be90`）；未引用 `Mirror128` 描述符与侧车均不存在。`results.json` SHA-256 `1dc87ae7311fb9a130820fc88a64350f778002ca8a7d79a22cde95c1748b3988`；`windows-check.json` SHA-256 `3af8eaee69ec804412d01d95b27ae235d818bbee0666c28cd116d8dfd8af3cdb`。

Web 正向补测：设置 `ME_ENGINE_ROOT` 为本工作树根目录后，执行 `crew-build -- <冻结 CLI> build <证据目录>/valid --target web-wasm --out <证据目录>/out-valid-web-reprobe`，退出 4，`WasmBindgenCliMissing: program not found`，要求 `wasm-bindgen-cli 0.2.130`。Rust 1.100.1 和 wasm32 目标已安装。Android PATH 与 JAVA_HOME 未提供 JDK；发现 Android Studio 自带 Java 25.0.4，但代码要求 17～21，默认 SDK 路径不存在，ANDROID_HOME／ANDROID_SDK_ROOT 未配置。Web manifest blake3 和 APK asset-index 因正向包未生成，无法核验；工具链齐备后需重跑对应正向构建并检查索引与字节闭包。

Windows 测试包约 64.6 MB；尝试清理 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_c1f7dc8d/out-valid-windows` 时自动审批策略拒绝执行删除，包仍在该路径。
