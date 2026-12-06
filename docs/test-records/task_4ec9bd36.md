# task_4ec9bd36 折线共享 Release 验收

结论：构建通过，折线验收失败，不放行；候选可供 task_4e74c75e、task_71518dec 在各自范围继续测试。未修改业务源码。集成 HEAD `ba47efd9950393fcdb83a636749be2db49aec15b`，tree `505378999285799cffe390ab83f210db1e279012`；已验证包含 `a6b8c2e`、`5213579`、`10a6d11`、`5b175cb`。Windows x64、默认 features、Release、locked、offline。Cargo.lock SHA-256 `236dce895a0b043aa7ff51dd739988c6b4476b01e37dcd1f83524c8029fca5f6`。

- 构建：`cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，共享 `G:/work/github/MEgine/target`，退出 0。
- 冻结目录 `G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/`；`candidate.json` SHA-256 `5829f16c2fa927fb98af4420eb492a02c029ea30228e438bd1f99b14c325d892`。
- Editor SHA-256 `22b9a074e53d7c8227ea8eeca2a777453d4e8731baa28db7159d1ad825b5e61e`；Player `712983f11b55aad31968ccece1b1a92d0e603c4351c37786ee5f89fc9990a331`；CLI `22e5160138defd334f6641fa8f6b7d84a582c68d17dd72b619461e1fff6e36e5`。
- 在仓库根目录分别运行 `G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/me-editor.exe --nographics --verify-line-renderer-2d G:/work/github/MEgine/tmp/docs-artifacts/task_4ec9bd36/editor` 和对应的 `me-player.exe`、输出目录 `player`；两端退出 1。Vulkan / AMD Radeon RX 6800 XT，256×256。
- LR-01：双端各 4/4；LR-02：各 4/4；LR-03：各 11/11；LR-04：各 10/10（含 Tilemap Z、层级排序）；LR-05：Editor 26/26。LR-06：Editor 2/7，Player 0/7。
- LR-07：33 对均有 Game PNG 的状态，解码 RGBA8 后逐字节比较，33/33 相同；没有首差。Editor 旧 RON / v61 有图，Player 两项失败无图；v64 双端均无图。因独立探针失败及画面缺失，LR-07 整体验收失败。比较回执 SHA-256 `5335c12703fd15cfe3e6a653bb17fd6a839bfafd7f8ea7d072998b18e25411fe`。

缺陷（需程序定位与修复后定向复测）：
1. LR-06 的 before-transform、before-save、reopened、binary-loaded 双端均在 `(96,96)` 实得 `[20,44,116,255]`，不满足 `[70,98,151,255]` 至 `[72,100,153,255]`；期望位于 `crates/me-ui-bridge/src/line_renderer_2d_evidence/fixtures.rs:210`，需判断夹具期望或渲染行为。
2. `crates/me-ui-bridge/src/line_renderer_2d_evidence.rs:285` 根据当前 schema 查找 `line-renderer-legacy-v64.bin`，实际文件不存在，两端 legacy-v64 失败。需提供对应接入前版本真实旧档并核实版本选择。
3. Player legacy-ron 和 legacy-v61 因脚本 GUID `6e25a5e7-a407-5247-870c-4ca49b3d74af` 预检失败；旧档引用见 `crates/me-scene/src/format/fixtures/line-renderer-legacy-v61.ron:65`，检查夹具项目资产装配 `crates/me-ui-bridge/src/line_renderer_2d_evidence/fixtures.rs:226`。旧档来源为 DD-06、提交 `6bf8a3eece9a5ed891de11951177e576213c6b72`，v61 BIN BLAKE3 `5bacb3f431600af60121705f90148d28386f9d8287ce26914c1f4c362f7a9bc0`。

原始报告和图片在 `G:/work/github/MEgine/tmp/docs-artifacts/task_4ec9bd36/`。Editor report SHA-256 `76a45880c7cbef6c5271cbfa2e0beba72bfd3ea0d533b634155831ced50133c9`；Player report `4fcec8be94710c7d2e93e9cbc82c4464ae0a42fdc013ac211c0f03678d35aab4`。视觉走查和修复后复测待后续任务；不能以双端图像相同代替独立真值通过。

## 修复合入后的共享 Release 复验

结论：LR-01～07 通过，放行 `task_924108f5` 使用此候选进行离屏视觉走查；`task_4e74c75e`、`task_71518dec` 可使用同一候选执行各自专项。此结论不替代其专项验收。上方 ba47efd 失败回执保留。

- 集成主干 `02e4d9256f3316d2a41f4b6219bbc499afe61142`，tree `67523059964b08f93812b86be34b796e5f6eb8c5`；工作树 `94fea78d80437edd00ec7d62ee0ee792c7042a5c` 与主干仅差本记录。`git merge-base --is-ancestor` 确认包含 `a6b8c2e`、`5213579`、`10a6d11`、`5b175cb`、修复 `d8373c1`，均退出 0。Windows x64 MSVC、Release、默认 features、locked、offline；Cargo.lock SHA-256 `236dce895a0b043aa7ff51dd739988c6b4476b01e37dcd1f83524c8029fca5f6`。
- 不存在匹配候选，使用共享 target 受管队列增量构建并原子冻结：`crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_4ec9bd36/retest-02e4d92/freeze-release.py`；实际构建命令 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，退出 0。构建日志位于同一证据目录的 `release-build.log`。
- 候选 `G:/work/github/MEgine/tmp/shared-release-candidates/02e4d92/`；`candidate.json` SHA-256 `6cc5c1f1fdb2cc0202db5443d357f1a678005b50dd06b90cb364f06110142102`。Editor `d432fa725fc23c191f21e97182f3c70382c789c1f3d0c6849b5149764d1bfc39`；Player `9e36e590f6ab9609f51addac35468f65a14f779307432e8f3292108f780ae4da`；CLI `acb5b086fda7c7971b547b225b71f9b2a86f71ca90fee22b10cb7f91b73ce8b2`。复算三端与清单一致。
- 仓库根目录运行 `G:/work/github/MEgine/tmp/shared-release-candidates/02e4d92/me-editor.exe --nographics --verify-line-renderer-2d G:/work/github/MEgine/tmp/docs-artifacts/task_4ec9bd36/retest-02e4d92/editor`，Player 同命令替换可执行文件与输出目录；两端退出 0。Vulkan / AMD Radeon RX 6800 XT，256×256，Rgba8UnormSrgb。
- LR-01 双端各 4/4；LR-02 各 4/4；LR-03 各 11/11；LR-04 各 10/10（含 Tilemap Z 和层级排序）；LR-05 Editor 26/26；LR-06 双端各 6/6。新场景保存前／重开和二进制加载，以及旧 RON／v61 图均存在；旧档原 16 个实体数据等价且无折线。旧档报告注明接入前提交 `2bcf5b9285101ab5b59ba96d8b920efe8ec6123c`、接入前 schema 61；RON BLAKE3 `c0b81fd860e691d9d4039abf966fc3939971ca1b461d6b5e4fb6a79fbc603226`，v61 BIN `5bacb3f431600af60121705f90148d28386f9d8287ce26914c1f4c362f7a9bc0`。接入前上一版即 61，按规格共用。
- LR-07 执行 `python G:/work/github/MEgine/tmp/docs-artifacts/task_4ec9bd36/retest-02e4d92/compare.py`，退出 0；对两端全部 35 对 Game PNG 解码 RGBA8，尺寸一致、逐通道最大差 0、缺图及失败探针 0。比较报告 SHA-256 `2f6e811a56194a17d5d133f29c561861cc5174c67de28c531763f26950a96ea6`；Editor 报告 `42d7dcf234eb62ad23d373343dca26821966fdcb7c71f2a5da68a3c3436126e6`，Player 报告 `9e125f9381f6fb2b416dae77bc09ba3aa72b77ff8b18f14125e6fe64d38f5b08`。报告、Scene 和 Game 原图位于上述 `retest-02e4d92` 证据目录。Scene 视觉走查由 `task_924108f5` 执行。
