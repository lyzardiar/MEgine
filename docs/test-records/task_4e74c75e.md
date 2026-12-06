# task_4e74c75e 开放边缘碰撞体共享候选验收

结论：复验通过，放行 task_ac4fd380 使用本次候选与离屏原帧走查。下方保留首轮失败回执。本任务未修改业务源码。

候选复用 `e7c3eef` 的冻结回执：集成提交 `ba47efd9950393fcdb83a636749be2db49aec15b`，tree `505378999285799cffe390ab83f210db1e279012`，Windows x64 MSVC、Release、默认 features、locked、offline。当前 HEAD、`rewrite/v2`、Cargo.lock 和 Cargo.toml 与候选一致，无重复 Release 构建。候选为 `G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/`，清单 SHA-256 `5829f16c2fa927fb98af4420eb492a02c029ea30228e438bd1f99b14c325d892`。Editor `22b9a074e53d7c8227ea8eeca2a777453d4e8731baa28db7159d1ad825b5e61e`；Player `712983f11b55aad31968ccece1b1a92d0e603c4351c37786ee5f89fc9990a331`；CLI `22e5160138defd334f6641fa8f6b7d84a582c68d17dd72b619461e1fff6e36e5`。Cargo.lock `236dce895a0b043aa7ff51dd739988c6b4476b01e37dcd1f83524c8029fca5f6`；Cargo.toml `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3`。

夹具 `crates/me-scene/tests/fixtures/edge-collider-round3/` SHA-256：truth `3c7fb1d396b47a98e65896df94cc459dc3dc7b68d9488a1a0c654ca66e630f82`；legacy61 BIN `ccca0cac79761c27355a051cb4239dfa69d36f54c7467c760156c4749f825311`；legacy61 RON `2bd1833b19159f286ae21663d0168ee875879ab9eadc748a34eea578cd8a491d`；legacy-source RON `71382a8924f9bbefd3c8aeac993a004103acd411d146f89db40a19f1098dada1`；Prefab `cb61aea325bab220a40cabbaf13272f3118038e0e45e262ec21e5b57cc9ed858`；变体 `a19015e72c4253424a9d15d9498e66da7684d1b236524d53ae8effd398ac4aae`。

运行命令：`crew-build -- python scripts/verify-edge-collider-2d.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/me-player.exe --output tmp/docs-artifacts/edge-collider-2d --fixtures crates/me-scene/tests/fixtures/edge-collider-round3`。退出 1；两端各 7 通过、1 失败，Editor 作者回执 3/3。回执及逐步采样在 `tmp/docs-artifacts/edge-collider-2d/run-327a0fb5/`，总回执 SHA-256 `d3b783e79f9a480033e3ce2e39315fe8329b4fed2eebf8cc645858eaca9f1c36`；25 张离屏图在该目录 Editor 各用例目录。Vulkan / AMD Radeon RX 6800 XT。

| 用例 | 实测结果 |
| --- | --- |
| EC-01 | 双端通过；自由端外 x=4.3 第 120 步 y=-18.660921。 |
| EC-02 | 双端通过；谷底第 120 步 (2.0000021, 0.2235641)，两支撑法线 Y 分量约 0.894427。 |
| EC-03 | 双端通过；开口射线 2.9 未命中，3.0 命中底边；顶点平距法线约 (0.707107, 0.707107)。 |
| EC-04 | 双端通过；镜像挂载射线 toi=5.25000048，恢复后第 0 步可查。 |
| EC-05 | 双端通过；触发、层掩码、生命周期与端点序列记录于逐步回执。 |
| EC-06 | 双端通过；非法链诊断、不可查及修复恢复记录于逐步回执。 |
| EC-07 | Editor 宽栏及 200 px 各 44 步通过，拖动、撤销、插删、取消、非法释放与只读等状态有记录和离屏图；Player 不适用。视觉走查由下游进行。 |
| EC-08 | Editor Play/Stop 作者回执 7 步通过；双端运行回放失败，0 步采样，无法宣称完整归档或旧档迁移通过。 |
| EC-09 | 双端通过；步 0/1 扫掠及传感器过滤记录于回执。 |

EC-08 失败复现即上述完整命令，或加 `--case EC-08`。`crates/me-scene/src/edge_collider_2d_probe/archive.rs:22` 对作者保存顶点做精确相等断言，实际 Scene 端点为 `[-1.0, 3.5762787e-7]`，期望 `[-1.0, 0.0]`；Editor、Player 均退出 1。请程序核对浮点投影与验收容差，修复后重跑完整作者保存、双端 RON/BIN、旧档、Prefab 和查询链路。首次尝试输出到 `tmp/docs-artifacts/edge-collider-2d-task-4e74c75e`，两端均拒绝目录、退出 1，未执行用例；日志在该目录 `run-4831b607/`。

独立真值：`crew-build -- python scripts/check-edge-round3-truth.py` 退出 0，9 份契约的独立几何和事件常量通过。既有回归：`cargo test -q -p me-physics --lib` 退出 0，106 通过、0 失败、1 忽略，涵盖固定步、事件、查询、Polygon 和 Composite；忽略项不计为通过。

补充分离 EC-08 的 Editor／Player 无作者场景运行长时间等待受管队列，取消排队，两个队列进程均退出 1，宿主未执行；不能作为旧档通过证据。完整链路修复后须补测独立 MSCENE61 迁移、RON/BIN 重存及 Player 作者场景联通。

## 修复后共享候选复验

复用 `994810d859b4bd69dd40889aed4be7f92f2c4264`，tree `c561a1dfaa294a869c59976c7a0a7421576daed6`；对比本任务起始 HEAD `07a59e7698619d78faba78b33b823d4c3b5ebce8`，`Cargo.toml`、`Cargo.lock` 和 `crates/` 无差异，已包含 EC-08 修复。Windows x64 MSVC Release、default features、locked、offline。与首轮候选比较，开放边缘相关差异为 EC-08 探针和归档核验；本次仍完整重跑矩阵。未重复编译。候选 `G:/work/github/MEgine/tmp/shared-release-candidates/994810d/`，candidate.json SHA-256 `6b1cca5fe3fbae915c809fd424d8e5cfdbc690da0953257778315f06cec7f054`；Editor `6aafe727bffc5825690dd7aea98273cd71d417b656638dc523719f459c817c85`，Player `ba4e2df1daf99316b7de2c3067ffce59d2cc2e5c20aeb26a0a3fd5003274d828`。此候选仅冻结 Editor 和 Player，无 CLI；本专项不运行 CLI。六项夹具 SHA-256 均与上方首轮记录一致。

命令：`crew-build -- python scripts/verify-edge-collider-2d.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/994810d/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/994810d/me-player.exe --output tmp/docs-artifacts/edge-collider-2d --fixtures crates/me-scene/tests/fixtures/edge-collider-round3`。总退出码 0；Editor、Player 均退出 0。EC-01～06、08、09 双端各 8 通过、0 失败；EC-07 仅 Editor，宽栏和 200 px 各 44 步通过；EC-08 Play/Stop 作者回放 7 步通过。两端 EC-08 各 20 个检查点覆盖真实作者保存、RON/BIN 重开、字段与 Prefab、独立 MSCENE61/RON 五形状迁移重存及未知魔数和截断拒绝。旧五形状 TOI `[2.5, 2.5, 2.5, 2.0, 2.5]`；作者坐标按 `1e-4` 容差检查，保存点和字段归档等值仍精确核对。

每端实测采样数：EC-01 484、EC-02 663、EC-03 6、EC-04 16、EC-05 628、EC-06 16、EC-08 20、EC-09 20。对应项目和先前采样见上表及新回执；跨包固定步、事件、查询、Polygon、Composite 复用上方 `me-physics` 106 项回归（候选 ba47efd，退出 0，1 忽略）。原始回执、逐步采样、25 张离屏图及宿主日志保存在 `G:/work/github/MEgine/tmp/docs-artifacts/task_4e74c75e/run-90a09b48/`；总回执 SHA-256 `70172197e79109f2c09d3eb4262aee2694b9d631534a187dfc555acc972e0cc1`，Editor 运行回执 `cef83905cf1fc1055f939716cf04c6883f89362f8243280ac7d28ed122ddd16d`，Player 运行回执 `8defbbb7f0ca816a62117727e3893d7757f57fc49dd8dfcd12934f1b3096fe61`，作者回执 `17ebdcaa392ddb83dfb86de6ad4aea1882bda5321abded5f34cae9295fe46b4b`。原始回执中路径指向运行时工作树，以上路径为保留副本。失败项 0；需要单例复现时在上述命令追加 `--case EC-08`。视觉审查由 task_ac4fd380 执行。
