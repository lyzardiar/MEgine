# subtask_c1f7dc8d：渲染纹理 CLI 构建闭包阶段记录

候选 `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`，冻结 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-cli.exe` SHA-256 `e3e8a38a49093295f3e3930aa6bbc7fe6bd147ff5d3e900a6f48eade7a7e526d`；实测 `Get-FileHash` 一致。范围为设计 `docs/designs/camera-render-texture.md` §3.3，不含平台运行。

临时目录 `tmp/docs-artifacts/testing-batches/camera-render-texture/subtask_c1f7dc8d/`：使用 `python scripts/generate-camera-render-texture-fixtures.py --project <目录>/valid --state S1-A` 创建独立工程（退出 0），引用 MiniMap256，Mirror128 未引用。复制为 missing（删除引用描述符）和 corrupt（将引用描述符宽度改为 0），脚本和工程均为轻量临时证据。

- 冻结 CLI `cook <目录>/valid` 退出 0，报告 4 textures、0 meshes；`Library/Cache` 有 4 个哈希命名 `.mcook`，其与 RT 纹素的独立对应关系尚未验证，不能据此签收无 RT 纹素。
- 冻结 CLI `cook <目录>/corrupt` 退出 1，报告 `RenderTexturePreflightFailed: ... InvalidRenderTextureSize: 0x256`。规格的退出码 3 是 build 的要求，不能用 Cook 结果代替。
- PATH 中未发现 `java`、`gradle`、`adb`、`wasm-bindgen`；`ANDROID_HOME`、`ANDROID_SDK_ROOT`、`ANDROID_NDK_HOME`、`JAVA_HOME` 未设置；`rustup target list --installed` 包含 `wasm32-unknown-unknown`、`aarch64-linux-android`、`x86_64-linux-android`。仅代表当前 PATH／环境，不能认定工具链一定缺失。
- `crew-build -- <冻结 CLI> cook <目录>/valid` 排队约 8 分钟仍未启动 CLI，队列当时正在执行其他 cargo 任务；已取消本单排队进程。没有构建退出码，也未生成包。未执行 Windows、web-wasm、android-apk 正向和 missing／corrupt 负向 build，未检查文件逐字节、死资产剔除、Web manifest blake3 或 APK asset-index。

后续复现：对 `valid`、`missing`、`corrupt` 分别执行 `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-cli.exe build <工程绝对路径> --target <windows|web-wasm|android-apk> --out <独立输出绝对路径>`；逐项记录退出码，正向校验 RT 及 .meta 与源文件逐字节一致、Mirror 及侧车不存在，检查 Web manifest blake3 和 APK `assets/mengine/asset-index.ron`，负向检查退出 3。验证 Cook 缓存内容或做有／无 RT 的差分，完成后清理生成的大包。本轮没有修改产品代码。

