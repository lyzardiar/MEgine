# subtask_95d7e539 · RI-06 Render Texture 验收

结果：通过。候选 `d3eace03257aa37a5fb7676635852658fc1b6959`，Release x86_64-pc-windows-msvc，默认特性；Editor SHA-256 `2f8c0bec0476b2ff35314e344f3ddeead8fc0794a3697bf3621aaab3b04c9ada`，与 `G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0/candidate.json` 一致。当前工作树 assets tree `474215239095e071cb66cee1e132bae60b70be7f` 与候选一致。AMD Radeon RX 6800 XT，Vulkan。范围为 RI-06 RT 像素和输入隔离，不含其他 RI-06 项。

在仓库根目录执行，`$editor='G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0/me-editor.exe'`，`$out='G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/rt-fixed'`：

```powershell
& $editor --nographics --verify-camera-render-texture "$out/suite"
& $editor --nographics --verify-camera-render-texture-runtime . RI-06-Pointer-Isolation 1280 720 "$out/pointer-1280x720"
& $editor --nographics --verify-camera-render-texture-runtime . RI-06-Pointer-Isolation 1024 768 "$out/pointer-1024x768"
```

三条命令退出码均为 0。套件两档各执行 S1-A、S1-B、S1-Stop、Sprite-Restore、S2-1 至 S2-5；首帧、空闲透明、同帧尺寸变更、反馈截断与恢复、停止恢复及 Sprite 恢复的内置像素和生命周期断言均通过。S2-1 每档反馈警告计数为 1，其他各阶段断言的警告数为 0。对 `rt-baseline/runtime/` 与 `rt-fixed/suite/runtime/` 同名 PNG 全部 26 张逐像素比较，尺寸一致，最大 RGBA 差均为 `[0,0,0,0]`，差异像素均为 0；包括两档各场景 game 及存在的附件和 play 图。

两档输入隔离各 6 条事件全部通过。离屏目标 `LiveProduced`，256×256，serial 1；两输入位置在监视图采样均为 `[0,0,255,255]`，覆盖断言为真。主按钮命中 3 次、点击 1 次，按下捕获 `HudMagenta`，释放后捕获为空。离屏按钮命中、接收、捕获和点击均为 0。

本地产物根 `G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/rt-fixed/`：`suite.log`、`suite/`、两档 `pointer-*/pointer-isolation.json`、`pixel-diff.json`。SHA-256：

- `suite/authoring-report.json`：`ec19ea7cdf87be0cbbff98c530fad78039f4b909bf2b5cf8dff573080fe80428`
- `pointer-1280x720/pointer-isolation.json`：`8b2077cbf17c038adf9c9fa2fbaa58f0821c085e7b3e8221d6590bb881b64e14`
- `pointer-1024x768/pointer-isolation.json`：`bba76373937960e1f4d7ede5ed07c57ccdc242b2650da011da0e7ebc41f8ffa3`
- `pixel-diff.json`：`6fcd1588b191c8c9498bcdb047523e571bb3ef9f3bf8038d042f4ce0ed132070`

待测项：本任务范围内无。风险：基线只保留上述 26 张 PNG，逐像素比较仅覆盖已保存图像；其余中间帧由候选内置断言验证。
