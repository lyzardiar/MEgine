# subtask_3f33f761：Sprite 双骨 IK 兼容门禁

- 候选：`ba47efd9950393fcdb83a636749be2db49aec15b`，Release x86_64-pc-windows-msvc，候选登记 `G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/candidate.json`。本工作树 HEAD 为 `a0e14b9a5dcc63201037e292c424cc6ba9fd037f`，场景版本 65；源码检查不能等同候选二进制。
- 旧 Bend 候选 `ba47efd`、其父提交及本工作树的 `assets/sprite-skinning-2d/scenes/Bend.mscene.ron` 原始字节 SHA-256 均为 `de742b94eca39ae6551d392a14f92a5d59454129000f87cc5d13f8a0a80f41a4`。
- `crew-build -- python` 调用 `scripts/verify-sprite-skinning-2d.py --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd`，仅将输出目录设为本单 compat；退出 0，31 项通过、0 失败。F0/F15/F30 Player、Editor 编辑态与播放态相对四位小数真值最大顶点误差分别 0、4.67049e-5、1.78814e-7，双端 RGBA 相同。图集重烘焙 padding 2→8 后像素相同，缺页回退源纹理像素相同；320×180、1280×720、1025×769 像素相机双端通过。原始报告 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/compat/run-6ea6e4c866/report.json` SHA-256 `9684f851441d770f95999b2b4287d843916c3478e97bc97c2f32240f94675b43`。
- 旧蒙皮 InvalidWeights：Editor 静态矩形回退，Player 退出 1 且无 PNG；该夹具无 IK，不能证明同实体 IK 挂起和零次生诊断。探针检查 Bend 的 -1/0/1 排序字段及画面，未独立覆盖 IK + SortingGroup、Light2D 光照组合。历史归档 IK 专项 `crates/me-scene/src/format/sprite_ik_tests.rs:113` 仅明确断言 v20 RON 补 None；未覆盖所有历史二进制、RON 与 scene_dirty。IK-UE-10 的重叠、退化注入及故障去重未在本次候选回放单独覆盖；不应由上述探针推断通过。
- `python scripts/check-arch.py` 退出 0，45 条软警告；`npm run check:asset-meta` 退出 0，141 资产，缺失、未跟踪、错误均为 0；`python scripts/check-sprite-ik-2d-fixture.py --contract-root .` 退出 0，13 场景、16 检查点、44 文件，夹具 SHA-256 `a1670a23397e4f35da6e2534a3b5eb641c8cb1403c9a37da80c706991f726bcb`。受管完整探针内 `cargo test -q --locked -p me-anim` 47 通过、0 失败。日志位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/compat/`。
- 待补测：`cargo test -q --locked -p me-scene sprite_ik_2d` 曾提交共享队列，长时间未获得队列，已取消；未产生退出码或测试结论。需补历史版本参数化、IK 同实体 InvalidWeights、IK 排序与光照及 IK-UE-10 故障注入探针，使用上述冻结候选复测。当前没有可定位为产品缺陷的失败；初次错误复用被 Editor 作者事务修改的临时工程导致 F15/F30 假失败，恢复原始夹具后 7/7 通过，正式受管脚本使用独立工程并通过。

## 返工补测（2026-12-06）

- 当前源码 `cargo test -q --locked -p me-scene sprite_ik_2d` 退出 0，7 通过、0 失败；`scene-tests-retry.log`。它针对工作树 `a0e14b9`，并非冻结二进制。附加 `me-render` 单测排队未运行，已取消；候选运行注入结果见下。
- 冻结 Player：对 K5 同实体注入 InvalidWeights，退出 1、无 PNG、无 `InvalidJointId`；Editor `--nographics --project ... --scene ...` 打开同场景退出 0，但该入口不提供 Inspector 或静态画面断言。`python G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/compat/injections.py` 复现；只修改临时夹具。零长度和零 scale 注入各输出一条对应告警，Player 退出 0、有 PNG、日志无 NaN。
- **失败 IK-UE-10：**双链共享 root/mid 时 Player 退出 0、画面正常，但输出两条 `OverlappingJointChain`，分别为 joint_id 1 和 2；要求为一条去重 WARN。复现命令同上，证据 `inject-overlap.log`；实现位置 `crates/me-render/src/sprite_ik.rs:281`，既有测试 `crates/me-render/src/sprite_ik_tests.rs:58` 固化了两条。需程序确认并修复告警粒度，之后重测。
- IK 目标为 `(0,2)` 的候选场景中加入 Global Light2D 与 SortingGroup，`python G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/compat/combo-probe.py` 退出 0：五个 Player 抓帧均退出 0；Gameplay 光照从 0 到 1 有 800 像素变化，光照层改 Background 与零光结果完全一致；父排序组 order -5 到 +5 改变 100 像素。此探针验证 Player，未独立做组合场景 Editor 对账。
- 历史归档：`legacy-ron-probe.py` 在冻结 Player 上将同一无 IK 场景标为 RON v2..v61，60/60 抓帧成功且 PNG 指纹相同；这不等于真实历史文件完整覆盖。真实无魔数 v2 二进制抓帧退出 0。`legacy-binary-probe.py` 从仓库选择 43 个不同魔数版本：29 个抓帧退出 0；14 个已解码进入渲染或资源预检后因缺少原始纹理、模型、脚本或 RenderTexture 退出，详细版本与原因见 `legacy-binary-summary.json`。其余版本无本次可用样本；没有证明全版本 `None` 和 `scene_dirty == false`。原文件均未改写。
- 上述四个探针、日志和汇总均在 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/compat/`。本轮报告依据实际可测范围交付；Editor 上游挂起提示、组合场景双端以及缺少真实样本的历史归档仍为未覆盖项。
