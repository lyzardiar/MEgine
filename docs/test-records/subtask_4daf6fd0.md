# subtask_4daf6fd0 · SS-03 夹具预检

- 检查版本：`3922e44`；当前分支未包含实现 `466d32b` 或 BIN 修正 `168320e`。`crates/me-scene/src/format.rs` 的 `SCENE_SCHEMA_VERSION` 为 53。不能使用当前版本声称完成指定候选验收。
- 变更：`scripts/ss03-preflight.py`，只读旧场景、输入及图集；写本地 `tmp/docs-artifacts/ss03-preflight.json`。不修改 `States.mscene.ron`、旧版输入或资产。
- 命令：`python scripts/ss03-preflight.py`；退出码 1。两个候选提交祖先检查失败；`74311f3` 的场景、输入及三个历史 BIN 字节一致；15 个切片像素 RGBA、元数据和图集条目通过。场景 SHA-256 `17541b75129618da3f8c053e77d04387685bdef11a86d06a8121e352b83c59b7`。
- 未实现及未执行：独立 SS-03 回放、逐步期望引用/事件/独立 RGBA 与 ROI 断言；空槽、坏 GUID、失效切片、未就绪和恢复、作者图、无目标、同态回退；打包依赖及重打包 UV、Alpha Hit 和遮罩。没有运行 Player 或打包，不能推断这些项通过。需集成指定实现与 BIN 修正后补齐回放并在冻结候选上运行；逐步保存命令、引用、事件、ROI 和退出码。
- 风险：预检只确认静态源数据与 Git 祖先关系，不证明运行时渲染、资产加载或发布正确；报告不包含候选二进制指纹。
