# subtask_4daf6fd0 · SS-03 夹具预检

- 检查版本：`3922e44`；当前分支未包含实现 `466d32b` 或 BIN 修正 `168320e`。`crates/me-scene/src/format.rs` 的 `SCENE_SCHEMA_VERSION` 为 53。不能使用当前版本声称完成指定候选验收。
- 变更：`scripts/ss03-preflight.py`，只读旧场景、输入及图集；写本地 `tmp/docs-artifacts/ss03-preflight.json`。不修改 `States.mscene.ron`、旧版输入或资产。
- 命令：`python scripts/ss03-preflight.py`；退出码 1。两个候选提交祖先检查失败；`74311f3` 的场景、输入及三个历史 BIN 字节一致；15 个切片像素 RGBA、元数据和图集条目通过。场景 SHA-256 `17541b75129618da3f8c053e77d04387685bdef11a86d06a8121e352b83c59b7`。
- 未实现及未执行：独立 SS-03 回放、逐步期望引用/事件/独立 RGBA 与 ROI 断言；空槽、坏 GUID、失效切片、未就绪和恢复、作者图、无目标、同态回退；打包依赖及重打包 UV、Alpha Hit 和遮罩。没有运行 Player 或打包，不能推断这些项通过。需集成指定实现与 BIN 修正后补齐回放并在冻结候选上运行；逐步保存命令、引用、事件、ROI 和退出码。
- 风险：预检只确认静态源数据与 Git 祖先关系，不证明运行时渲染、资产加载或发布正确；报告不包含候选二进制指纹。

## 返工记录

- 合入 `168320e`（包含 `466d32b`）到本分支，合并提交 `f36cd19bfea4806250fb12c919a2230912814d25`；`python scripts/ss03-preflight.py` 退出码 0。
- 增加 `crates/me-ui-bridge/src/ss03_reference_tests.rs`：回放 On 槽空缺时四种非 Normal 状态对应共用槽、共用槽不可用时不串入 Normal 并回退作者图、未就绪与恢复、无效目标。`cargo test -q -p me-ui-bridge canvas_sprite_swap -- --nocapture` 在受管队列等待超过 8 分钟，未开始编译，随后中止（退出码 1）；新增测试未运行，也未验证能否编译。
- 增加 `scripts/ss03-replay.py`，独立生成临时场景并运行 Player 无头帧：`python scripts/ss03-replay.py --player G:\work\github\MEgine\target\release\me-player.exe --output tmp/docs-artifacts/ss03-replay`，退出码 1；四次 Player 均退出 0，事件均为空，ROI `[900,190,940,210]`。可用切片 1 的阳性对照与作者图相同，中心 RGBA `[97,54,31,255]`、RGBA SHA-256 `ccd01f2d76c7d82f190056928bb1befe0ee3c1b3fcc028b1d290a375d477d3b4`、差异像素 0；无效路径和失效切片同样为 0，但由于阳性对照失败，它们不能判通过。逐步命令、输出和帧见 `tmp/docs-artifacts/ss03-replay/`。
- 该共享 Player 指纹为 `7d3b68d4e39b96acaf6907e9132c54a9438743b1a0d969249a10bac99f196fd3`，未确认由指定合并提交构建；不能将阳性失败定位为该提交的产品缺陷。必须用冻结候选重跑。
- 仍缺坏 GUID、实际未就绪及恢复的无头运行回放、打包保留及重新打包 UV、换图前后 Alpha Hit 和遮罩的独立逐步验证；现有脚本也没有完整事件、逐状态 RGBA 真值及 On 回退像素断言。不得将本记录视为 SS-03 验收通过。
