# task_f1ad6e6e｜共享 Release 验收进度

- 基线：`4dbf631a9a5afe836a0b227f6a5bfc8f9853eb14`，`git ls-remote origin refs/heads/rewrite/v2` 退出 0，远端 SHA 相同。三项前置 `67bfd72`、`5ce8edf`、`109458c` 的 `git merge-base --is-ancestor <sha> HEAD` 均退出 0。
- 查验 `G:/work/github/MEgine/tmp/shared-release-candidates/`：无 `4dbf631` 清单；对仓库可识别的候选逐一比较 `Cargo.toml Cargo.lock crates .cargo`，均有超过五处路径差异，不能认定源码等价。目标配置：Windows x64 Release，Editor、Player、CLI。
- `cargo build --release -q -p me-editor -p me-player -p me-cli` 进入受管队列，等待期间未开始本次构建；最终人为中止，退出 1。没有产出本候选的二进制、SHA-256 或 candidate.json。重新执行相同命令并冻结产物后继续验收。
- `python scripts/verify-animator-override-layer.py --prepare tmp/docs-artifacts/task_f1ad6e6e/replay-project` 退出 0。仅生成隔离夹具，不代表 Animator 功能通过。
- 未执行：ECHO、CMP、AOL 候选双端 PCM 与差异回执、低通／混响顺序、v4 到 v5、隔离 Cooked Player 首抽头、Web／Android 发布、Animator 权重与事件及旧档双端回放；三项离屏走查。无本候选功能通过或失败判定。
- 后续入口：冻结 Editor 执行 `--nographics --verify-audio-mixer tmp/docs-artifacts/task_f1ad6e6e/mixer --capture-audio-mixer-frames`，其中含 Echo 与 Compressor；Animator 双端命令和核对见 `docs/test-records/task_909a981f.md` 的待批次验证。原始夹具路径 `tmp/docs-artifacts/task_f1ad6e6e/replay-project/`。
- 风险：共享队列耗时及未完成候选验证；现有上游结果不能替代本基线结果。

## 返工实测｜候选 dfa4efd

- 基线 `dfa4efdec4dbd127c5bcf06db10eafd1e1945307`，工作树 `90cd490` 与基线仅本任务文档不同。`cargo build --locked --release -p me-editor -p me-player -p me-cli --bins --message-format=short` 退出 0，Windows x64 默认特性。清单 `G:/work/github/MEgine/tmp/shared-release-candidates/dfa4efd/candidate.json` SHA-256 `909126f51f1b40b95d3a02ff28a0323c13720a109cead902dc9aa958de144a4c`。
- 二进制 SHA-256：Editor `cf9a2788824b400e5c6dcaa3c24439894c72d3bc27782d96f7abaf41e73817fd`；Player `053d4a732b11f4749a85dc7617a3b19608dee0db22ab54078b77742919393f1c`；CLI `451569dfcf3e2a9f887db6e4fb143972f967fe38f36a9ebeb8122e3e791e74c1`。
- `me-editor.exe --nographics --verify-audio-mixer tmp/docs-artifacts/task_f1ad6e6e/mixer --capture-audio-mixer-frames` 退出 1：19 通过、1 失败。`AMX-11` 的 `Btn_MixerAddGroup overflows the pane`；ECHO-U01～06、CMP-U01～06、LP-07、RV-07 通过。回执 `mixer/audio-mixer-editor.json` SHA-256 `24bad1e9174ecf77f9ca7c9b2355bd0553673138a0eb6d1a71893339d18b0d9a`。Echo 和 Compressor 离屏帧分别在 `mixer/echo-u06-frames/`、`mixer/cmp-u-frames/`；各抽查 200 px 帧。CMP 作者回执含 v3、v4 保留及 v5 保存后的回声／压缩器参数。
- `crew-build -- python tmp/docs-artifacts/task_f1ad6e6e/pcm/run_pcm.py --candidate G:/work/github/MEgine/tmp/shared-release-candidates/dfa4efd` 退出 0：6 案 Editor、Cook、包内 Player 均退出 0，包内 Player 指纹及 Mixer 原字节一致，双端最大差 0，旁路逐位一致；串接首帧 1903，123.5 ms 首抽头 5928，压缩器启动最大误差 `1.7796094e-8`。`pcm/comparison.json` SHA-256 `f63dcf5c3a19ab0929e5a0f017fdf57d38ab41fca40fbff211f18ca4485b582c`。
- `python tmp/docs-artifacts/task_f1ad6e6e/pcm-dynamic/run.py` 退出 0：4 案双端最大差 0，回声旁路清尾、反转和停源保尾，以及压缩器旁路通过；稳定旁路逐位一致。`pcm-dynamic/results.json` SHA-256 `25d52f8f14675c1136ad3c65a69def59286b828089f18ccd95b90a41acf21a48`。动态完整矩阵未覆盖。
- `powershell -NoProfile -ExecutionPolicy Bypass -File tmp/docs-artifacts/task_f1ad6e6e/anim/run.ps1 -Candidate G:/work/github/MEgine/tmp/shared-release-candidates/dfa4efd` 退出 1。Editor 和 Player 各自的原始 oracle 在缺轨 F4 期望 50、实际 10；两端原始 8 组 JSON 一致。夹具 Rising 状态循环而 Clip 是 Once，隔离副本关闭状态循环后两端均为 50，诊断回执 `anim/diagnosis.json` SHA-256 `76757578bbe3c8f2e60f2fa75434c2607756ea5ac05eca480625a62254dfc9da`。应修复夹具后重跑原始验收。首次执行策略拦截退出 1，重试采用进程级 Bypass。未发现 Animator Layers 专用作者离屏入口；骨骼、打断锁定、事件预算、混合树／子状态机兼容及 Cook VFS 未执行。
- Web：冻结 CLI `build tmp/docs-artifacts/task_f1ad6e6e/publish/project --target web-wasm --release --out tmp/docs-artifacts/task_f1ad6e6e/publish/web` 通过 `crew-build --` 执行，退出 0；包内 Mixer 与源逐字节一致，SHA-256 `2651a95bdef9f6abaa6ccd0d05ab1c65f404b24acabbd693779e24ec1964793da`，回执 `publish/web-audit.json`。Android 首次退出 4：`AndroidNdkMissing`，日志 `publish/android.log`。
- 压缩器释放补测：受管 Cook 无缓存夹具后，`python tmp/docs-artifacts/task_f1ad6e6e/pcm-release/check.py cooked-clean` 退出 0；双端最大差 0，帧 48000～52800 最大误差 `4.388e-9`。回执 `pcm-release/results.json` SHA-256 `2489801da5030f930811d52285e5f487b282477a628b06827744fa4c0233083c`。首轮夹具误带旧缓存，保留原始日志，不作通过证据。
- Android 重试：补装任务目录 `publish/sdk/ndk/27.2.12479018`、`publish/tools/gradle-8.10.2` 后，第二次退出 5，缺 `libclang.dll`；将 NDK 29 的 `toolchains/llvm/prebuilt/windows-x86_64/bin` 加入 `LIBCLANG_PATH` 和 `PATH` 后，第三次双 ABI 编译完成，但退出 5，`ApkSignVerifyFailed`，SDK 35 apksigner 报 `java.io.IOException: Bad pathname`。日志 `publish/android-retry.log`、`publish/android-r2.log`、`publish/android-r3.log`。未产生正式 APK，包内审计未执行。定位线索：`crates/me-cli/src/web_build.rs:172` 规范化生成 Windows 长路径，`crates/me-cli/src/android_apk/signing.rs:14` 将路径传给 Java；需程序确认并修复。
- 复现 Android：设 `JAVA_HOME=F:/work/mercury/core/Tools/Android_Dev/jbr-17.0.14`、`ANDROID_HOME=F:/unity_official/Client/2022.3.62f3c1/Editor/Data/PlaybackEngines/AndroidPlayer/SDK`、`ANDROID_NDK_ROOT=<本任务 publish/sdk/ndk/27.2.12479018 的绝对路径>`、`ME_GRADLE_BIN=<本任务 publish/tools/gradle-8.10.2/bin/gradle.bat 的绝对路径>`，并将 SDK 的 `ndk/29.0.14206865/toolchains/llvm/prebuilt/windows-x86_64/bin` 加入 `LIBCLANG_PATH` 与 `PATH`；执行 `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/dfa4efd/me-cli.exe build tmp/docs-artifacts/task_f1ad6e6e/publish/project --target android-apk --release --abi arm64-v8a,x86_64 --out tmp/docs-artifacts/task_f1ad6e6e/publish/android`。

## 整合修复复验｜候选 a224d65

- 基线 `a224d65c8a4cde0b96f1540f863dcef067f0f747`；构建工作树 `f35a4414387323628e7037104e98f6cce11a8236`，源码与基线相同，差异为本单文档。包含 AMX 修复 `da5a4be`、夹具修复 `fac65e6`、签名修复 `52b8436`。冻结目录 `G:/work/github/MEgine/tmp/shared-release-candidates/a224d65/`，`candidate.json` SHA-256 `20d50f651c2503266b05b202c1dac9aaf6fd1d2bb69e1a90836a8d59c6a1ecd2`。Windows x64 MSVC，Release 默认特性；Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。
- `cargo build --locked --release -p me-editor -p me-player -p me-cli --bins --message-format=short` 受管执行，退出 0，耗时 16 分 05 秒。Editor SHA-256 `e92dbea94c06e1bbf7fc643f3b649c2f905be1eb06b7f3932da355505bb53c5c`；Player `af004d407f8e86c40140ef6d7e16091e752fdec85f76021305280f5a1a833909`；CLI `7df38591d21d6fbe6e561d38be4400bd1907580d5289c63d3657e92cf4cfef20`。
- 冻结 Editor `--nographics --verify-audio-mixer tmp/docs-artifacts/task_f1ad6e6e/a224d65/mixer --capture-audio-mixer-frames` 退出 0，20/20 通过，包括 AMX-11、ECHO-U01～06、CMP-U01～06、LP-07、RV-07。`audio-mixer-editor.json` SHA-256 `28641bbbca3a39f024b37cd09fabdded39582d3f274985fe1dffaca6ba77319e`。AMX-11 窄面板添加分组和焦点回放通过。
- 同候选离屏走查入口：`tmp/docs-artifacts/task_f1ad6e6e/a224d65/mixer/echo-u06-frames/` 和 `cmp-u-frames/`，抽查两个 200 px 帧；原图 SHA-256 分别 `f5bbc2e51da28f5bba2a8477a024a43577945ebbc7eb1f51a274ca42e9570e04`、`e440c88c5aad9a8c01225b4547b1b5f76e11dfd55582eba25fe359294a100982`。Animator Layers 作者操作和离屏抓帧入口未实现，第三项走查未执行，应补充自动化入口后重验。
- `python tmp/docs-artifacts/task_f1ad6e6e/anim-a224d65/run.py` 退出 0；Editor 和 8 次 Player 均退出 0，AOL-05～07 oracle 通过，8/8 完整 JSON 一致，包括缺轨 F4 和旧档。`anim-a224d65/report.json` SHA-256 `97301f8b3eaf13df5648ef6499c3082eb48f0ff99f4c30284f7f212db726fe37`。
- 旧工作树 `ed9c23a` 定向测试 `cargo test --locked -q -p me-cli web_animation_override_layer_packages_zero_weight_clip_and_sprite`、`cargo test --locked -q -p me-scene --lib override_layer_vfs_preserves_base_when_the_extension_has_an_invalid_type` 均退出 0、各 1 项通过，覆盖 Cook 内容 VFS 加载及异常扩展降级；并非新候选 Cooked Player 实跑。现有 trace 入口限制 RON 夹具，动画 Cook 后 Player VFS 回放仍未执行，应补充无头入口。骨骼、打断锁定、事件预算和混合树／子状态机兼容专项仍未执行。
- 新候选 Editor 采样 `python tmp/docs-artifacts/task_f1ad6e6e/a224d65/pcm-editor-only/run.py` 退出 0，6 项采样和 6 个锚点通过：首帧 1903、123.5 ms 抽头 5928、压缩器启动最大误差 `1.7796094e-8`。报告 SHA-256 `9fae679cff91feb16f5309557534b772517d115e77598f323b45875ccbfdfc58`。
- 复制旧 Cook 数据并替换为新候选 Player：`python tmp/docs-artifacts/task_f1ad6e6e/a224d65/pcm-replay-dynamic/run.py` 退出 0，4 个动态案例双端 PCM 最大差 0；`python tmp/docs-artifacts/task_f1ad6e6e/a224d65/pcm-release-replay/check.py cooked-clean` 退出 0，释放窗口两端差 0、最大误差 `4.388e-9`。首次 Editor 输出目录已存在退出 1，重试新目录退出 0。报告 SHA-256 分别 `25d52f8f14675c1136ad3c65a69def59286b828089f18ccd95b90a41acf21a48` 和 `598a7d56f7f878644bf4bfd0e4c03544b70359654376e0bc87fb80667e46b8e5`；旧 Cook 资产不能替代新 CLI Cook。
- `crew-build -- python tmp/docs-artifacts/task_f1ad6e6e/a224d65/pcm/run_pcm.py --candidate G:/work/github/MEgine/tmp/shared-release-candidates/a224d65` 退出 0；6 个夹具各 Editor、Cook、隔离包内 Player 共 18 次退出 0，双端最大差 0，首帧 1903、首抽头 5928、旁路逐位与压缩启动锚点通过。回执 `a224d65/pcm/comparison.json` SHA-256 `f63dcf5c3a19ab0929e5a0f017fdf57d38ab41fca40fbff211f18ca4485b582c`。
- `crew-build -- python tmp/docs-artifacts/task_f1ad6e6e/a224d65/pcm-dynamic/run.py` 退出 0；新 Cook 包的 4 个动态案例双端事件帧一致、PCM 最大差 0。回声清尾、反向、停源和压缩器旁路通过。`a224d65/pcm-dynamic/results.json` SHA-256 `25d52f8f14675c1136ad3c65a69def59286b828089f18ccd95b90a41acf21a48`。
- `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/task_f1ad6e6e/publish/a224d65/run-android.ps1` 最终退出 0；冻结 CLI 的 `build <project> --target android-apk --release --abi arm64-v8a,x86_64 --out <output>` 退出 0。APK 含双 ABI；apksigner v1／v2 均 true、退出 0，`zipalign -c -P 16 -v 4` 退出 0，包内 Mixer 与源字节一致，SHA-256 `2651a95bdef9f6abaa6ccd0d05ab1c65f404b24acabbd693779e24ec1964793da`。APK `publish/a224d65/android/audio-mixer-snapshots-debug.apk` SHA-256 `b3e2dcec0ab453f8da593eaa234b554aae149c778b3f709ef54a339a79763aa8`；回执 `publish/a224d65/results.json` SHA-256 `d20c580330ef5504e0ca148da0ce19497a04aa99c54c7fd52c61c03604b64d82`。首轮探针因清单字段不匹配退出 1，未调用 CLI，修正后重试通过。当前签名实现使用 debug keystore；正式商店签名及设备运行未验证。

## 再次返工核对｜入口补丁尚未合入

- 远端主干 `7561a2324d8dd9905fbd1a804b997a5af9d417c1`；本工作树 `f406121a9facb5f3f3e151b0bd2bf908048b0dc0` 已含 `16a675a`。`git log --oneline 16a675a..7561a23` 显示新增 SpriteShape Inspector 修复和 Inspector 验收，未含 Animator 补测入口。`git diff --stat a224d65 16a675a -- Cargo.lock Cargo.toml crates .cargo third_party` 仅有粒子编辑器变更；代码检索 `--verify-animator-override-layer` 仍仅有固定步回放入口，尚无 Layers 作者离屏及 Cooked Player VFS 覆盖层追踪入口。不得将 `a224d65` 或 `ed9c23a` 标为含补丁候选。本轮未新建 Release 候选。
- `cargo test --locked -q -p me-scene --lib override_layer` 首次退出 1，`target/debug/build/indexmap/aa539bf35c2dd87b/fingerprint/invoked.timestamp` 路径缺失，未运行测试；同命令受管重试退出 0，8 通过、0 失败、516 过滤，包含事件顺序、共享预算和中断锁定的源码级测试。此结果不代替含补丁候选双端专项。
- 保留上文 `a224d65` Mixer、Animator 双端、Android 和 `dfa4efd` Web 证据。Animator Layers 作者离屏、Cooked Player VFS 及骨骼、中断锁定、事件预算、混合树／子状态机四类完整候选专项未执行；需先合入入口补丁，再冻结或复用同源候选并按变更影响复验，提供第三项视觉入口。回声及压缩器候选帧路径和指纹见上文。

## 含入口集成候选 f27f1b6

- 主干 `f27f1b639c5af97a9db4e8639432a2852065d403` 含 `task_f019984e`，构建树 `bef2b3c01ec5c8786adfa5f76d3c1a30a71acace`；`git diff --quiet f27f1b6 HEAD -- Cargo.toml Cargo.lock .cargo crates third_party scripts` 退出 0。遍历共享候选清单并比较源码、锁文件和配置，无匹配候选。`cargo build --locked --release -p me-editor -p me-player -p me-cli --bins --message-format=short` 受管执行退出 0，耗时 16 分 14 秒。冻结 `G:/work/github/MEgine/tmp/shared-release-candidates/f27f1b6/`；`candidate.json` SHA-256 `66772c0529cc628aea80879c7bc4b3bcd49dc91153f3ad2feb661ac172f5fd7e`。Windows x64 MSVC，Release 默认特性，Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。Editor、Player、CLI SHA-256 分别为 `4a6981a7a49a4f9b72d7d5977891fbf0dc4abc7bdc5e223688c8c1f088cebfc5`、`022d2918d4b8918ade63eae6bcc9d29b0a85ca66fad622945efcecae2c333daf`、`7fd46e351f99f3be2ecc9e54de859ed7b848f89b9ba2dafcc783de0fe7f7542d`。
- `python scripts/verify-animator-override-layer.py --prepare tmp/docs-artifacts/task_f1ad6e6e/f27f1b6/replay-project` 退出 0。冻结 Editor 的 `--nographics --verify-audio-mixer tmp/docs-artifacts/task_f1ad6e6e/f27f1b6/mixer --capture-audio-mixer-frames` 退出 0，20/20 通过，包括 AMX-11、ECHO-U01～06、CMP-U01～06、LP-07、RV-07。`mixer/audio-mixer-editor.json` SHA-256 `11ec68f76ef5f8fe0dcc7f025a9720b9d346f773b23a6275594956c34263ace3`。
- 三项视觉入口均指向同候选：回声 `f27f1b6/mixer/echo-u06-frames/mixer-200.png` SHA-256 `f5bbc2e51da28f5bba2a8477a024a43577945ebbc7eb1f51a274ca42e9570e04`；压缩器 `f27f1b6/mixer/cmp-u-frames/compressor-mixer-200.png` SHA-256 `cc988aa56c0cc3309d29c6e41179535991d09dd35ef235c6b82c1359e3f11589`；Animator 失败阶段帧 `f27f1b6/author/409/weight-0.5.png` SHA-256 `2bc558f40d00df3b69d265f04cb3c5d8da66b411deb894a9e594e9e4f180797c`。路径均相对 `tmp/docs-artifacts/task_f1ad6e6e/`，Animator 帧仅供定位失败，不能作为通过证据。
- `me-editor.exe --nographics --verify-animator-override-layer-authoring tmp/docs-artifacts/task_f1ad6e6e/f27f1b6/author --project tmp/docs-artifacts/task_f1ad6e6e/f27f1b6/replay-project` 退出 1，独立目录重试退出 1，错误 `AnimSaveAssetBtn center hit ""`。409 px 窗口顶部工具栏右侧裁切，保存按钮不可命中；入口首次失败即返回，381／200 px、保存重开、Preview 和 Play 未执行。`author/409/verdict.json` SHA-256 `84170d83429a4b669f295ffabcac96575421bdce82a0289cd031bfac7a462e67`。应修复裁切或命中及可独立选择宽度，再复验。
- 冻结 Editor 基础和特殊回放及脚本 `--check`、`--check-special` 均退出 0；`python tmp/docs-artifacts/task_f1ad6e6e/f27f1b6/runtime/run-player.py` 退出 0，Player 11 个场景及 oracle 均退出 0，11 对 JSON 全等，覆盖缺轨 F4、旧档、打断、锁定和共享事件预算。`runtime/dual-report.json` SHA-256 `7c72ea59cb7b9d5c18e76121ec88456e97c5950c6651a800a97b3aa6f867e46f`。
- `python scripts/verify-animator-override-layer.py --compatibility <冻结Editor> <绝对路径>/runtime/compatibility` 退出 0；1D、2D、子状态机的基线、零权重及半权重对照均通过，回执 `runtime/compatibility/compatibility.json` SHA-256 `5ddafda9a306376b3176612ac0b1a9d9dc623ab0dc2d74834851145f9045067c`。骨骼最短弧和 Stop 释放有前置源码单测 1 项通过，候选脚本未提供骨骼夹具，Release 候选骨骼实跑未执行。
- `crew-build -- python scripts/verify-animator-override-layer.py --cooked G:/work/github/MEgine/tmp/shared-release-candidates/f27f1b6/me-cli.exe tmp/docs-artifacts/task_f1ad6e6e/f27f1b6/cook-probe/project G:/work/github/MEgine/tmp/docs-artifacts/task_f1ad6e6e/f27-cook/out tmp/docs-artifacts/task_f1ad6e6e/f27f1b6/cook-probe/editor` 短路径重试退出 0：weight-0 和 override-transition 的 Cook、隔离包内 Player 均退出 0，包内 VFS 加载 `.mscene.bin`，两条轨迹与候选 Editor 一致。缺专属 Sprite 的负例 Cook 按预期退出 3、Player 按预期退出 1，均含 Override Layer 诊断。回执 `G:/work/github/MEgine/tmp/docs-artifacts/task_f1ad6e6e/f27-cook/out/cooked-comparison.json` SHA-256 `779645268550945afde1a3143a84230312b846a95c3fc2cf7c774510844c3097`。首次隔离目录过深导致 Windows copytree WinError 3、驱动退出 1，CLI 未启动；日志 `f27f1b6/cook-probe/driver.log`。重跑需使用新的空输出目录。
- 保留 `a224d65` 双端 PCM、Android 验签和 `dfa4efd` Web 通过证据；本次补丁涉及 Animator 探针、Player 验证入口和场景证据，未重跑 Android 与 Web。整单因 Animator 作者回放失败、候选骨骼专项缺夹具而不通过。

## 修复合入检查

- `git fetch origin rewrite/v2` 退出 0；检查时主干为 `2c8ab23f6dd9ed0f4518edd4562c1b987aae4130`，`git merge-base --is-ancestor f27f1b6 origin/rewrite/v2` 退出 0。`git diff --name-only f27f1b6 origin/rewrite/v2 -- Cargo.toml Cargo.lock .cargo crates third_party scripts` 仅列出外部项目对话框和 SpriteShape Inspector 的三个文件；未发现本单作者栏裁切修复或骨骼候选夹具。
- 已检查共享候选目录及相关提交；未发现包含上述修复的集成候选。`f27f1b6` 仍保留上一节的通过与失败证据，不能作为修复后的验收结果。本次未构建新候选，未重复运行无修复版本。
- 待程序修复作者工具栏裁切及提供骨骼候选夹具并合入主干后，冻结或复用同一集成 Release，重跑 409／381／200 px 作者回放、骨骼最短弧与 Stop 释放及受影响回归，再更新三项视觉走查入口。当前作者回放失败，后两档与候选骨骼专项未执行；整单未通过。总台账由制作人按本分片汇总。

## 含窄窗和骨骼修复的候选 735f657

- 签收基线核查 `c81b1be`。远端 `rewrite/v2` 为 `735f657157d098d1c9f01802586832e2d3abbc73`，`git merge-base --is-ancestor bd078d5 735f657` 退出 `0`。本工作树 `8cba88d1d7bbefcf92b5139ae9a4fdbbb6c55cd4` 与该主干仅有两份 QA 文档差异。核查 38 份冻结清单，未找到相同构建输入。
- `cargo build --locked --release -p me-editor -p me-player -p me-cli --bins --message-format=short` 使用受管共享 `target/`，退出 `0`，Cargo 用时 16 分 07 秒。构建日志 `release-build.log` SHA-256 `ce478391717172fb51e4cf0f107dd2ca549b1f39ba5cb9a86d521d2e2972e690`。Windows x64 MSVC，Release 默认特性，Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。
- `$candidate` 为 `G:/work/github/MEgine/tmp/shared-release-candidates/735f657`。`candidate.json` SHA-256 `46772f9126a3fc7acf8762dd66c7ce266c510ea38b2d6e0ce40babd1741fc884`。冻结后重新核对三文件字节数和 SHA-256，均与清单一致。

| 文件 | SHA-256 |
| --- | --- |
| `me-editor.exe` | `447a25bed983aa652d3ecd8acefff6ab368878110a3bb2ac6104ec9221805608` |
| `me-player.exe` | `d7de134d868ce6b27b9101a25655cb523d8a4e00b24170577b50c15a70d9e911` |
| `me-cli.exe` | `fe8f2e7865988f6c38cad19eb843a698eee5d50ffedc3b36d2505eff70a2429c` |

`$run` 为 `G:/work/github/MEgine/tmp/docs-artifacts/task_f1ad6e6e/735f657`。以下证据路径相对 `$run`。

| 验收项 | 实际命令 | 退出码及实测结果 |
| --- | --- | --- |
| 作者夹具 | `python scripts/verify-animator-override-layer.py --prepare "$run/fixture-preflight/author"` | `0`，日志 `fixture-preflight/prepare-author.log` |
| 骨骼夹具预检 | `python scripts/verify-animator-override-layer.py --prepare-bone "$run/fixture-preflight/bone"` | `0`，生成四个场景，日志 `fixture-preflight/prepare-bone.log` |
| AOL-U01～07 作者三档 | `& "$candidate/me-editor.exe" --nographics --verify-animator-override-layer-authoring "$run/author-single" --project "$run/fixture-preflight/author" --width $width`，`$width` 依次为 `409`、`381`、`200` | 均为 `0`，逐档 36／35／35 个检查帧。Save 中心命中、保存重开、Preview 和 Play 通过，200 px 的短视口滚动及 Graph 返回通过。`author-single/exit-codes.json` 记录四次退出码。 |
| AOL-U01～07 全档入口 | `& "$candidate/me-editor.exe" --nographics --verify-animator-override-layer-authoring "$run/author-all" --project "$run/fixture-preflight/author"` | `0`，三档共 106 个检查帧。实测报告 `author-all/{409,381,200}/verdict.json`。 |
| 骨骼最短弧与 Stop | `python scripts/verify-animator-override-layer.py --bone "$candidate/me-editor.exe" "$candidate/me-player.exe" "$run/bone"` | `0`，四案双端轨迹对账通过，各进程退出 `0`。实测 F0 旋转 `170°`、`175°`、`180°`、`−170°`，平移和缩放通过。Stop 后覆盖为空、两个关节恢复绑定姿态。`bone/bone-comparison.json` SHA-256 `e350f56707eac8fab17e5bce5b4568ac3638f643fbaacfa64eeefc84bbaa8900`。 |

- Animator 视觉走查入口 `author-all/{409,381,200}/`，含保存、重开、Preview 和 Play 的离屏帧。200 px `saved.png` SHA-256 `ac7e200f081675953da4285aae239200c4f1dec5db35a097ab0680cd0a1b183e`。
- 既有证据按原候选保留。`dfa4efd` 的 Web 和定向双端 PCM、`a224d65` 的双 ABI APK 签名验签与 PCM、`f27f1b6` 的 Mixer、Animator 轨迹和 Cooked Player VFS，以及 `289084e` 的八项源码测试。修复后的 Mixer 走查、Animator 共享轨迹兼容和隔离 Cook 回归待本候选分项回执。

## 主干候选 d7b2d47 验收

- 远端 `rewrite/v2` 为 `d7b2d4758fc3a67354c20ec9c2b52da3983cac39`。三项前置合入点为 `84ec4b3`、`2d421ae`、`5a6fba1`；作者与 VFS 入口合入点为 `f27f1b6`，窄窗及骨骼修复合入点为 `735f657`。`git merge-base --is-ancestor bd078d5 origin/rewrite/v2` 退出 0。
- 复用 `tmp/shared-release-candidates/d7b2d47/candidate.json`。目录相对共享仓库 `G:/work/github/MEgine`。二进制构建提交为 `a0a08175d86ca7e019d2fad0c39ed79c87151038`，与候选主干仅有 QA 文档差异，当前验收工作树与主干的非文档差异为零。目标为 Windows x64 MSVC、Release、默认特性。
- 清单 SHA-256 `c067bde3297822d26e6ca2f32818cd34e53ad074b441e7741547e74fb4c77ddf`，Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。清单记录的原构建命令为 `cargo build --locked --release -p me-cli -p me-editor -p me-player --bins --message-format=short`，退出 0。本轮核对锁文件及三份二进制 SHA-256 后直接复用。

| 二进制 | 实测 SHA-256 |
| --- | --- |
| `me-editor.exe` | `bc68b728d7421c9b7ef38a56a49218211f3380d23d83b357d162a0f367b82df7` |
| `me-player.exe` | `ee2a6fcbe643c7d09353ee98e6ae3e641d360e32cb5606baa447bf2b294fdec9` |
| `me-cli.exe` | `5192f6e9d438c92b741f2e587d4f49a07873b8e06e431f9ad9c376acde841b31` |

`$candidate` 为清单目录的绝对路径。`$run` 为 `G:/work/github/MEgine/tmp/docs-artifacts/task_f1ad6e6e/d7b2d47`。从当前托管工作树运行以下命令。

| 验收项 | 实际命令 | 实测结果 |
| --- | --- | --- |
| Mixer | `& "$candidate/me-editor.exe" --nographics --verify-audio-mixer tmp/docs-artifacts/task_f1ad6e6e/d7b2d47/mixer --capture-audio-mixer-frames` | 退出 0，20 通过、0 失败。覆盖 AMX-11、ECHO-U01～06、CMP-U01～06、LP-07、RV-07。v4 回声档保留，保存 v5 后回声和压缩器参数对账通过。 |
| Animator 作者夹具 | `python scripts/verify-animator-override-layer.py --prepare "$run/author/project"` | 退出 0。 |
| Animator 作者回放 | `& "$candidate/me-editor.exe" --nographics --verify-animator-override-layer-authoring "$run/author/frames" --project "$run/author/project"` | 退出 0。409／381／200 px 分别检查 36／35／35 帧；三档 Save 命中、保存重开、Preview、Play 通过，200 px 短视口滚动与 Graph 返回通过。 |
| 骨骼最短弧与 Stop | `python scripts/verify-animator-override-layer.py --bone "$candidate/me-editor.exe" "$candidate/me-player.exe" "$run/bone"` | 退出 0，双端四案均通过。旋转为 170°／175°／180°／−170°，平移与缩放对账通过，Stop 后覆盖清空且两个关节恢复绑定姿态。 |
| Animator 双端轨迹与专项 | `python "$run/runtime/run-regression.py"` | 退出 0，11 对完整 JSON 轨迹相等。权重、缺轨 F4、旧档、事件顺序、打断、锁定、共享事件预算通过。Editor 的 1D 三案、2D 五案、子状态机一案的基线与覆盖权重对照通过。子命令和退出码见 `runtime/receipt.json`。 |
| Animator 隔离 Cooked Player VFS | `crew-build -- python scripts/verify-animator-override-layer.py --cooked "$candidate/me-cli.exe" "$run/runtime/project" "G:/work/github/MEgine/tmp/docs-artifacts/task_f1ad6e6e/d7-cook" "$run/runtime/editor"` | 驱动退出 0。weight-0、override-transition 的 Cook 和 Player 均退出 0，包内 VFS 加载 `.mscene.bin`，轨迹与同候选 Editor 相等。缺 `UpperFrames.png` 时 Cook 退出 3、Player 退出 1，均为预期且含 Override Layer 诊断。 |

| 共享证据（相对 `$run`） | SHA-256 |
| --- | --- |
| `mixer/audio-mixer-editor.json` | `e215bb817cd65f65f9d6a86933016b7d7f82c24e3591a267f2054e35b2652d2b` |
| `bone/bone-comparison.json` | `55b489da194918d590a883704e76100b16a539e5aaff3fdfc0802b1bdf658e28` |
| `runtime/receipt.json` | `d3d4f61fd5a342db2c115060615e800476bb7b7bfca02401b2e9078bd7a35635` |
| `runtime/compatibility/compatibility.json` | `5ddafda9a306376b3176612ac0b1a9d9dc623ab0dc2d74834851145f9045067c` |
| 回声走查 `mixer/echo-u06-frames/mixer-200.png` | `f5bbc2e51da28f5bba2a8477a024a43577945ebbc7eb1f51a274ca42e9570e04` |
| 压缩器走查 `mixer/cmp-u-frames/compressor-mixer-200.png` | `b535b66f0d5a5090e757b1d1f06643c6b28c978ce6f1358b4b54b48dfb1ae80a` |
| Animator 走查 `author/frames/200/saved.png` | `ac7e200f081675953da4285aae239200c4f1dec5db35a097ab0680cd0a1b183e` |

- Animator 三档的完整阶段和截图索引在 `author/frames/{409,381,200}/verdict.json`。
- Cook 证据位于共享 `tmp/docs-artifacts/task_f1ad6e6e/d7-cook/`。`cooked-comparison.json` SHA-256 `b6927b4512cfc87eec4aabfbea2df254a263d37c8fcef8f5c1670fd7a56ed4f1`。两案的 VFS 回执分别在 `weight-0/package-vfs.json` 和 `override-transition/package-vfs.json`，负例日志在 `weight-0/`。
- 交叉核对旧候选 `735f657` 的三份分项回执，Mixer 20/20、Animator 11 对及图兼容、VFS 两案与缺 Sprite 负例通过。见 `subtask_34d795c8.md`、`subtask_561da9a5.md`、`subtask_3cfbf595.md`。
- 保留 `289084e` 的八项源码测试，以及 `f27f1b6` 的 Mixer、双端轨迹和 VFS 回执。当前差异未涉及 Mixer DSP、归档、PCM 捕获、Cook CLI 或发布实现。本轮沿用 `dfa4efd` 的 Web 和 PCM、`a224d65` 的隔离 Cooked Player PCM 与双 ABI APK 验签证据。隔离 PCM 六案最大差 0，首抽头帧 5928。Android v1/v2 与 16 KiB 对齐通过，使用调试密钥。正式商店签名、浏览器实机及 Android 设备运行未执行。历史 JSON 回执按原字节保存在共享 `tmp/docs-artifacts/task_f1ad6e6e/prior-evidence/`。
