# task_b12e4e13 Canvas SR-05 透明及模态切换指针释放

依据 [Canvas 读屏 §4 SR-05](../designs/canvas-screen-reader.md) 和 [Canvas Group §2](../designs/canvas-group.md)，在 `crates/me-ui-bridge/src/canvas_input.rs` 和 `canvas_pointer.rs` 跟踪在途捕获的可见状态和模态范围。已捕获控件从可见变为全透明，或被新模态排除时，在重布局的捕获复核阶段取消。抑制持续至匹配的左键松开或宿主取消。已透明但仍接收射线的控件可以接受一个新的物理手势。

## 修复前

主工作区 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_27baf85f/release-500e0f3/dynamic/receipt.json` 的 SHA-256 为 `5679cd56e4ad526a1e306b44a373296bfab984617fcdfa907f617d2cbaa454d8`。透明／模态各两条冻结 Editor／Player `pointer.ron` 回放，四个进程均退出 `0`，四条断言均失败。目标失效帧焦点已分别转到音量／确认，第 4 帧旧请求均为 `stale`，同帧迟到松键仍触发一条 `toggle_value_changed=true`。原始 argv、二进制指纹、回执及两端 `gamepad.ron` 通过对照均在原索引中。

## 定向验证

在主工作区 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_b12e4e13/input/` 为 `transparent` 和 `modal` 各复制原 `assets/`、`pointer.ron`、`gamepad.ron`。复制后实算两份指针输入均为 SHA-256 `a2dae203583744a7ead518842281c752900b29870f05041f00aedd89f5b54d48`，手柄输入均为 `fe35fba0006236e2ce6c270736388f1b4deb44203e22f2ede81597a94f0ed902`，场景均为 `2c382ed7eee84d0a5af23433eb2a8bd794abe74ae416039a3cdf735d97823ce7`。每类变异分别使用对应的原 JS，透明脚本 SHA-256 `c9f5bec6846c794761ab59361e68c1b23d10d3d71b43cdb0ecfb9903340ae1bb`，模态脚本 SHA-256 `780e56848257c558ed9396754d8a5b327656d1542826f960bf317cffc911dc8f`，复制前后均一致。

`crates/me-ui-bridge/src/canvas_a11y/tests/pointer_release.rs` 用共享运行时加载原场景、运行实际 JS 并按原 RON 帧顺序输入。Editor 和 Player 的原输入相同，共享路径每组只执行一次。另核对新的正常点击、透明热区、滚动裁切及右键不能结束左键抑制。

```powershell
$env:ME_SR05_DYNAMIC_FIXTURES = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_b12e4e13/input'
cargo test --locked --offline -q -p me-ui-bridge --lib --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' -- canvas_a11y::tests::pointer_release::sr05_frozen_pointer_and_gamepad_replays --exact --ignored --nocapture
```

原始输出为同任务证据目录的 `targeted.log`。固定 Release Editor／Player 复跑沿用旧回执索引中的实际 argv、隔离项目和判据，由 QA 批次执行。

两处实现和两处测试文件的 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` 解析均退出 `0`。Git 工作区与暂存差异检查均退出 `0`。首轮定向命令未指定 `--lib`，在共享 `target/debug/build` 写入 `unicode-ident` 依赖描述时遇到 Windows 错误 3，退出 `101`，回放未启动，日志为 `targeted-cache-error.log`。原命令重试进入实际回放，透明指针和滚动控制通过，测试在校验正常手柄按下时退出 `101`。原冻结回执在第 2 帧有一次 South 按下的合法 Toggle 值变，第 4 帧松开无新增。定向用例据此核对两项独立行为，首次实跑日志为 `targeted-first-runtime.log`。

最终定向测试退出 `0`，1 通过、0 失败，运行 0.38 秒。透明和模态两组指针均在第 3 帧对原 `音乐` 发送一次 `ReceiverInvalid` 取消，同帧焦点分别为 `音量` 和 `确认`。第 4 帧旧请求均为 `stale`，松开已消费且无命中、接收者或回调。两组手柄各保留第 2 帧一次合法值变，第 4 帧无新增。各路径后续新的合法点击均为一次回调，重复松开无新增；透明热区和滚动裁切对照通过。`targeted.log` SHA-256 `ffe33451c668afa4f0e9689fad934290e4e895cb2a66e4f4ebf8f5a266659cc2`，`targeted.exit` 实际值为 `0`。
