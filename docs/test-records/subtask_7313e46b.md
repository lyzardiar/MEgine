# subtask_7313e46b · 2D 物理、跟随相机与旧档复核

冻结候选 `abeccee25392194bdbf9bdd0b12f3f842fc64dca`；工作树 HEAD `15ece912d88d591cdc5053b51a659e6fdb810ae1` 与该提交的 Cargo.toml、Cargo.lock、crates 和插值夹具差异检查退出 0。使用共享 `G:/work/github/MEgine/target`，仅运行后台测试。证据目录 P=`G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-abeccee/`；本单日志目录 L=`G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/subtask_7313e46b/`。

## 既有原生回归复核

P/physics-commands.json SHA-256 `dffb17a222370250624ebeb70b755ab24438892b71eeda78ef00d3180b316a74`，Editor 无头验证与 Player 0/36/90 帧离屏抓取均记录退出 0。P/physics-editor.log SHA-256 `ed1c22e31c6ffcc4f88fa09cd04b81b347d11b9af2d1a0a42cbc742baac2ab90`，记录场景线框、初始射线、90 步位置及触发事件和编辑器验收通过。Player 抓取退出 0 本身不证明全部像素真值。

P/camera-regression/summary.json SHA-256 `856368d8c03c0e1ccdf192f39c866a3a91cb74820d7adcb463f6f3776ce25fe9`，候选提交相符，35 项通过、0 失败，58 条命令退出码均为 0。复用首轮记录，没有重新运行原生回归。

## 旧档及 Cook 证据边界

`crates/me-scene/src/format/physics_tests.rs:268` 使用冻结 MSCENE44 BIN 和缺字段 RON，断言整个解码 SceneAsset 等值、重编码后整个对象往返等值，显式断言 Actor 默认 None、速度 (128,64)，Gate 是无刚体传感器。夹具还包含名称、实体 ID、父子关系、变换、场景重力、刚体种类／阻尼／角速度／CCD／休眠及圆碰撞体；完整对象相等证明两个输入在当前解码后的值相同，非对每个字段独立固定期望值。旧档实跑 RI-01 轨迹仍缺证据。夹具 BIN SHA-256 `16afbfa18c90d52caa33359fa4f10771d803515c8e54ede3fb5d64001a91e553`、RON `5297a50d3001847296a238b3f358761673dbb521019532055f9076826ed526d2`。

P/editor/ri-08-authoring.json 和 `crates/me-editor/src/headless_rigidbody_2d_interpolation/author.rs:128` 检查作者态整个 Actor Rigidbody2D、位移／旋转／缩放保存重开；并非所有场景／物理字段比较。P/fixture.json 记录 Cook 退出 0；P/cooked/assets/scenes/RI08.mscene.bin SHA-256 `c7eef1f26c1ca3abb5748f36575d5d5e4e7095d11922b2c210480079676f4961`，作者态 RON SHA-256 `21a2526de9dad7537dfbf966795ac7a779346eb8d9c256f73aeFDA79615c8895`。Player 对保存件的无头抓帧日志 `ri-08-player-archive.log` 报 `draws=0`；退出 0 和单色图不能证明 Cook 后插值或其他字段正确。需补 Cook BIN 解码逐字段比对及旧档实际轨迹，无现有证据表明字段损坏。

## 定向测试结果与可追溯性

候选对应源码差异检查：`git diff --quiet abeccee25392194bdbf9bdd0b12f3f842fc64dca HEAD -- Cargo.toml Cargo.lock crates assets/rigidbody-2d-interpolation`，退出 0。下列 Cargo 均走 PATH 中受管队列，后台执行，日志路径均在 L。

| 实际命令 | 命中／结果／退出码 | 日志 SHA-256 |
| --- | --- | --- |
| `cargo test -q -p me-scene --lib camera_follow` | 21 命中，21 通过，0 失败，退出 0 | scene-camera-final.log `33a358fee632986b091352c3ce4d153b093bea38d96637f28895f1d940fdce7e` |
| `cargo test -q -p me-scene --lib physics` | 39 命中，39 通过，0 失败，退出 0 | scene-physics-final.log `bab0eb2aa6e29eff22ce64e70a4db326e3fb0c68ae0df6204b3ea6af1ad493fd` |

首轮其他日志未保存完整命令行，不能将其当作可完整复现的命令证据：me-app 3 通过 0 失败（app.log `835a2a6ea72c52b475cd23e8e1bff9bf4e6dd0d51a125cb014bb04cbe85e93e6`）；me-physics 命中 40、39 通过、1 忽略、0 失败（physics.log `273ad7df626253bc9363bd1e7a7a254162c953f82136fcc0a1e5d6ae05e17309`）；me-render 命中 1、1 通过、0 失败（render.log `0c739d9e0a70d493fed275485314e25925e752792ccc8980f06af42f791aaad4`）；me-scene 插值命中 1、1 通过、0 失败（scene-interpolation.log `9e3f951cc348289daca48f27a5787937ba35bc196a28fa766fe9391c9b8d664b`）。四份 exit 文件均记录 0。尝试补跑 `cargo test -q -p me-app --lib` 等命令时在队列等待约 8 分钟后中止，未产生测试结果；后续三包补跑未执行。此前 scene-camera.log 有 E0063 编译失败（退出 101），本次相同范围重跑通过；未确认其原因，不据此声称产品缺陷已修复。

待补：各包首轮命令及筛选名的可追溯证据，旧档运行 RI-01 轨迹，Cook 输出字段与输入的逐字段对账。复现旧档默认值检查：`cargo test -q -p me-scene --lib rigidbody_interpolation_defaults_in_frozen_v44_and_legacy_ron`；场景物理筛选不保证命中该名称。需对 Cook BIN 解码并对比保存前的完整 SceneAsset，检查插值字段与其余场景／物理字段；当前证据不支持完整 RI-08 签收。
