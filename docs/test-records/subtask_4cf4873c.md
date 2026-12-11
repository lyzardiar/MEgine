# subtask_4cf4873c · Mixer 低通生产 DSP 与会话

依据低通规格 §2、§4 和混响验收回执 `git show fc0c3c2:docs/test-records/task_fcd1777a.md`。候选提交可用 `git log -1 --format=%H -- docs/test-records/subtask_4cf4873c.md` 查询。[低通规格](../designs/audio-mixer-group-low-pass-round3.md)

## 接口与变更路径

- `crates/me-audio/src/lib.rs` 从 `me_project` 重导出 `MixerLowPassDef { cutoff_hz: f32, bypass: bool }`。`mixer_session.rs` 提供 `AudioEngine::mixer_group_low_pass(id) -> Option<MixerLowPassDef>` 和 `AudioEngine::set_mixer_group_low_pass(&mut self, id, value) -> Result<(), AudioError>`。读接口返回最后接受的参数。写接口校验既有插入和 `20..=20000 Hz`。
- `crates/me-audio/src/mixer_low_pass.rs` 在分组混响和推子之前处理左右声道。稳定旁路保留输入位模式，清零历史，继续推进截止斜坡。5 ms 截止与参与度斜坡各自推进。系数在初始化、采样率变化和新截止目标生效时计算。逐样本低通路径仅执行数值运算和状态更新。
- `crates/me-audio/src/{mixer_insert,mixer_graph,mixer_reverb,mixer_snapshot,scene}.rs` 共享既有渲染边界和插入斜坡实现。低通与混响各有命令序号。快照更新保留两种插入命令。有效 Solo 掩码变化和换场清历史。暂停冻结，单步按实际渲染帧推进。会话和设备轨道重建从空历史与当前配置目标开始。
- `crates/me-audio/src/{mixer_low_pass_tests,mixer_reverb_tests,mixer_tests,tests}.rs` 增加低通覆盖、更新组构造和 v1／v2／v3 干声夹具。已核对基线含 `24c5707`，Editor 与 Player 换场均调用音频场景重置入口。

## 定向检查

在工作区根用 PATH 中的 Cargo 和主工作区共享 `target/` 执行。上游模型提交 `5bef02c` 已进入父任务 `fe32b54`。测试临时使用该提交的 `crates/me-project/src/audio_mixer.rs`，Git blob 为 `bc41cba75ff7f0d893afc3772aaecc529b656f97`，结束后还原工作区的模型文件。下列命令可在包含该模型提交的候选上复跑。

```powershell
cargo test --locked --offline -q -p me-audio --lib mixer_ -- --nocapture
git diff --cached --check
git diff --cached --name-status -- docs
```

- Cargo 退出 `0`。28 通过、0 失败、14 过滤。包含 10 项新低通测试及既有 Mixer 与混响回归。
- LP-01 验证旧版和当前工程干声、稳定初始旁路逐位一致，双声道隔离通过。LP-02 的 200／1000／10000 Hz 实测增益均在规格 `0.02 dB` 容差内。LP-03 对 3200 帧按独立权重求和比较，验证 240 帧端点、打断、同帧提交、稳定旁路清零与重新参与。
- LP-04／05 验证子组与父组静音历史连续、低通在混响前、快照先提交及后提交时三个同帧命令均生效。数值使用规格 `3e-6` 逐样本容差。
- LP-06 验证 Solo 掩码变化清祖先历史、重发保留历史、Pause 游标停在 1050、Step 实推进 800 帧并与连续渲染逐位相同。两种换场快照策略重新验证了首帧正零、截止斜坡继续及 4800 帧正零。Stop→Play、图重建和模拟设备丢失路径通过。API 的非法值拒绝及两个合法端点通过。
- 首次 Cargo 退出 `101`，编译指出混响访问了已移入共享模块的私有字段。改用斜坡完成状态方法后复跑通过。日志留在主工作区 `tmp/docs-artifacts/subtask_4cf4873c/`。最终 `mixer-tests-final.log` SHA-256 为 `283c7a38281f8433ce24bf0753e56cc632614c8917b64cf41f6f9aba990396c8`。

## 待批次验证

共享 Release 候选的 Editor 与 Cooked Player 仍需分别对独立 PCM 真值运行 LP-01～06，重点重取两种场景切换、Editor Stop→Play 和 Player 重启证据。作者事务和 Cook 由对应任务验收。当前递交的换场与设备检查走 `me-audio` 生产入口和无头混音器。
