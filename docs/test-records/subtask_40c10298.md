# subtask_40c10298 · Player Input Actions 原生离屏探针

## 变更与注入层级

- `crates/me-player/src/native_canvas.rs`。探针以生产 `WindowEvent` 分派函数接收 winit 光标移动、鼠标、修饰键、窗口焦点与 IME 事件。winit 的 `KeyEvent` 含私有平台字段，键盘从生产 `WindowEvent::KeyboardInput` 分支共用的字段入口注入，保留物理键映射、按放／连发、文本、合成事件与窗口焦点判定。
- 原生输入队列按生产帧入口进入 `PlayerCanvas::apply_native_frame`，使用 300×180 的 Canvas、真实的 `UiInputField` 和动作求值器。探针全程无 OS 窗口、全局键鼠注入或实时外设，平台剪贴板、手柄轮询、候选窗定位与光标写入仅在生产窗口存在时执行。
- 核对 `docs/designs/input-action-bindings.md` §3.1、§3.3、§5.2 和 `docs/test-records/task_6ee1ef99.md`。基线包含 `c1be923`，`crates/me-player/src/audio_capture/tests.rs:71` 仍为 `Some(me_scene::scene_switch::SceneChangeKind::Single)` 精确断言。

## 定向验证

```powershell
cargo test --locked -q -p me-player --bin me-player native_canvas::tests -- --nocapture
git diff --cached --check
npm run check:asset-meta
```

日志目录为 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_40c10298/`。

- 最终 Cargo 退出 0，7 通过、0 失败、54 被过滤，测试执行 0.04 秒。日志 `player-native-canvas-final.log`，SHA-256 `08b0a9197d4fac9926b44293ef00981216af831d005e6903b64cb5077a5ea7c1`。
- 五键逐个按放。左、右、中、后退、前进分别只产生绑定动作的 `Started` 和 `Released`，两帧间保持，释放后持有集为空，且 `just_released` 是唯一置位的边沿状态。
- 键盘和窗口焦点。Space 按下启动 Jump，连发保持且无新事件。失焦立即只产生 Jump 的 `Canceled`，无 `Released`，按键、鼠标保持集和宿主修饰键清空。失焦期间的新键鼠按下被拦截。重获焦点时连发和旧键松开均无动作，合成按下被拦截，新物理按下和松开重新产生一对正常边沿。
- IME。点击输入框当帧取消 D 的 MoveRight，左键动作被 Canvas 拦截。Space 输入普通空格，预编辑 `ni` 使 Canvas 进入组合态，预编辑未写入提交文本。下一帧提交 `你好` 并按 Escape，文本精确为 ` 你好`，清除组合态、文本焦点、导航焦点和原生 IME 所有权。预编辑与提交两帧的动作事件和持有集均为空，Jump、Pause 未触发。D 连发不重启移动，松开 D 不产生孤立释放，新按 Space 与 D 正常恢复各自动作。
- 暂存差异检查及资产元数据检查均退出 0。暂存的文档只有本单回执，资产检查报告 0 缺失、0 未跟踪、0 错误。

## 待批次验证

完整 F01～F18、双端双分辨率和跨进程重开沿用前置回执的批次范围。窗口接口调用以及 OS 投递属于本离屏探针的覆盖边界。
