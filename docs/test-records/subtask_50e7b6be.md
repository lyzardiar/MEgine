# subtask_50e7b6be：渲染纹理空闲资源与旧档补验

候选：Windows x64 Release `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`，清单 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/candidate.json`。Editor、Player、CLI SHA-256 分别为 `fb5ee70bbca45d143bc2c8e0ea2cd2fc789049a3b10f75f43e270b4ee8363288`、`49e7710bb0c830f13fa9401a0706f8f526ea59bf0000b86f43e8dadeebe464ca`、`e3e8a38a49093295f3e3930aa6bbc7fe6bd147ff5d3e900a6f48eade7a7e526d`，与清单一致。当前 HEAD 包含候选提交。验证平台 AMD Radeon RX 6800 XT、Vulkan，全部无头。

- 候选正对照：`G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-editor.exe --nographics --verify-camera-render-texture-runtime . S1-A 1280 720 tmp/docs-artifacts/subtask_50e7b6be/positive` 退出 0；`LiveProduced`，256×256，slot 5，像素及生命周期断言通过。日志 `tmp/docs-artifacts/subtask_50e7b6be/positive.log`。
- 空闲资源验收未通过证据门槛：候选公开的探针未输出扫描未引用 RT 的驻留字节或分配槽位总数。`crates/me-render/src/render_texture.rs:43` 的公开状态只有单资源 slot，不含驻留字节；`crates/me-render/src/render_texture/pool.rs:53` 的内部字节计算未由候选无头入口输出。不能以活动纹理槽位 5 或源码推断替代未引用 RT 实测；需程序提供可读取池内实际 targets 字节和 RT 槽位计数的无头探针，重测扫描前后及同环境正对照。正对照也未实测字节。
- 固定旧档 `crates/me-scene/src/format/fixtures/render_texture_v57.ron` 与 `render_texture_v57.mscene.bin`：前者原名不是 Player 接受的场景扩展名，复制为 `tmp/docs-artifacts/subtask_50e7b6be/legacy.mscene.ron`，SHA-256 与原件相同 `b0021179f102f8e94ba34823b5a7e99389a326d64d1c0f4b13284c4725b1df88`。BIN SHA-256 `0fb6a5c7aae05d9922e9aac3533e9299e50f7ac360a23342ac5d0785d49e5e9f`。分别执行 `me-player.exe --project . --scene <旧档路径> --headless-capture <输出PNG> --width 320 --height 180`，均退出 0；两图 SHA-256 均 `a2f80e24f1c66e1daa33309596e887004cf1cab5bee2449870be95ff80935df1`。日志在本任务产物目录。两次均提示 `assets/legacy.png slice=7` 缺少 Sprite 源或侧车，走 missing-source checkerboard；故该候选实测仅证明两种档案加载后缺图行为一致，不能证明原 Sprite 实际显示或主相机角色。
- 源码定向旧档测试：`cargo test --locked --offline -p me-scene render_texture_v57_ron_and_bin_use_public_loaders -q --lib`；该测试调用正式 `load_scene_ron` / `load_scene_bin`，比较场景并验证恢复的 Camera3D、无 RT 绑定、Sprite 路径、切片 7、Sliced、alpha 0.25。执行结果见下方补记；源码测试属于当前工作树的构建，不能冒充冻结候选运行时观测。

范围仅上述补验；无业务源码修改。产物与日志 `tmp/docs-artifacts/subtask_50e7b6be/`，不提交截图与原始日志。

源码测试结果：共享构建队列等待超过 4 分钟后主动中止，进程退出 1，测试未启动、无通过或失败判定；需在队列可用时重跑。
