# subtask_c332a056 · 3D CPU 粒子固定步与运行会话

## 变更范围

- `crates/me-vfx/src/{config_3d,simulation_3d,runtime_3d}.rs` 提供作者组件、世界空间 CPU 内核、只读快照和 Game／Player 会话资源。与 2D 共用 `emission.rs` 的量化与 Q32 时序、`sampling.rs` 的 PCG 范围采样以及 `config.rs` 的曲线求值与基础校验。
- `crates/me-scene/src/{lib,hierarchy}.rs` 注册三维固定步，在固定脚本、物理写回及脚本物理事件之后刷新场景先序并传播位姿。Editor 的 `main.rs`、`scene_ops.rs`、`scene_document.rs` 和原生 Player 的 `main.rs` 接通 Play、Stop 与换景重置。

## 共用接口

- `ParticleSystem3D::validate()` 返回可定位到字段的 `ParticleValidationError`。纹理引用使用 `sprite_guid: Option<AssetGuid>`、`sprite_path: String`、`sprite_slice_id: u32`。
- `ParticleSimulation3D::{new,new_preview,with_capacity}` 创建各自的固定步池。调用 `sync_inputs` 提交完整 `EmitterInput3D` 集合，按需显式 `play(key)`，再调用 `step`。Game／Player 由 `Time::fixed_step_seconds()` 初始化会话。
- `ParticleRuntime3D::simulation()` 和 `ParticleSimulation3D::{emitter,emitters,quads}` 提供只读数据。每发射器快照报告实际种子、固定步、`ParticleStats3D` 和 `ParticleDiagnostic3D`。粒子快照含世界中心、全边长、线性 RGBA、出生序号、层级先序、混合模式与纹理引用。`particles()` 含零尺寸／零 Alpha 的存量，`quads()` 提供裁切和排序前的可绘制输入。

## 本次定向验证

- `git diff --cached --check` 退出码 0。逐文件运行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>`，15 个改动的 Rust 文件均解析成功，退出码 0。
- `cargo test -q -p me-vfx particle_3d` 重跑退出码 0，10 通过、0 失败。覆盖 F0–F7、出生序号 0／1／4、跨轮余数 F4、PCG 槽 3／4／5、父级位姿改变、生命周期曲线、诊断与恢复、2D／3D 预算隔离、全局死亡先回收及正式池上限。首次运行因共享发射结束步的 crate 内可见性报 E0616，退出码 1，由 `f61765e` 修复。
- `cargo test -q -p me-scene --lib particle_3d_samples_after_script_physics_and_events` 退出码 0，1 通过、0 失败。验证固定阶段顺序、父级禁用及 Stop 清池。
- 两条测试使用代码候选 `f61765e` 和共享 `G:/work/github/MEgine/target/`，输出为终端回执。内核测试位于 `crates/me-vfx/src/simulation_3d/tests.rs`，场景接线测试位于 `crates/me-scene/src/hierarchy.rs`。

## 待批次验证

- 集成作者归档、Cook、预览 UI 和广告牌渲染后，复核旧 RON／二进制兼容和 Play／Stop 作者值恢复。用冻结双端候选验证实际每相机 `submitted_quads`、离屏像素和空场景基线。
- 本单覆盖 P3D-01、P3D-02 的共用内核和 P3D-05 的池预算部分。绘制提交计数由相机渲染路径验证，批次原始证据路径为 `tmp/docs-artifacts/`。
