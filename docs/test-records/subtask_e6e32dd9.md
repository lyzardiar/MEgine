# subtask_e6e32dd9｜AspectRatioFitter Player 动态帧与输入取证

- `crates/me-player/src/{args.rs,canvas.rs,canvas_events.rs,canvas_events/aspect.rs,headless_capture.rs}` 接入共享协议 `99453c9`。Player 配对识别 `AspectRatioProbe` 和 `--canvas-aspect-report`，默认从首个探针步开始，可用 `--frames` 显式预热。原有三种脚本格式沿用现有分支。
- 每步先应用夹具编辑和同步布局，再用 native Canvas 路由输入、跑一次固定步。采证读取 Presentation 使用的宿主 `CanvasFrame`，报告节点、轴来源、滚动、命中、像素及路由实际返回的滚轮消费和按钮点击。脚本请求的留帧用 `<capture-stem>-frame-NNN.png`。JSON 的 `png` 字段标记该帧文件，最终 PNG 沿用 `--headless-capture` 路径。

## 定向实测

主工作区产物目录为 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_e6e32dd9/`。从仓库根目录执行以下命令，复用主工作区 `target/` 并全程后台离屏。

```powershell
cargo test --locked -q -p me-player --bin me-player -- canvas_events:: aspect_probe_report
cargo build --locked -q -p me-player --bin me-player
python -B G:/work/github/MEgine/tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_e6e32dd9/native-smoke.py
```

- 定向测试 9 项通过、0 项失败、34 项过滤，退出 `0`。`me-player-directed.log` SHA-256 `eb17dec284a08aa5cb283c18dffd69c62287bb24120963b3c311794467f95c1d`。
- Debug 构建和最终原生回放校验均退出 `0`。AR-04、AR-06 共 6 帧 JSON、3 张指定帧 PNG。AR-04 外侧裁剪前后分别命中／未命中，裁剪开启当帧继续派发内侧点击。AR-06 消费滚轮并移到距顶 180，缩宽首帧偏移和溢出量均为 80，尾项内点真实派发点击，外点无命中且为背景。
- 无效滚轮输入和缺失采样实体各退出 `1`。`CanvasAcceptance`、`CameraStackProbe` 和普通输入脚本各退出 `0`。`native-receipt.json` 保存七次进程实际命令、退出码及报告和 PNG 指纹，SHA-256 `e375a24b815fea603ba47ce636e8ca861b223ddaade50b2f502609cfb823ee6f`。`native-receipt-first.json` 保留早期夹具快照缺少 Camera3D 必填字段时的加载失败，最终回放使用 `3f94472` 的正式夹具生成器。

## 待集成验证

- 双端驱动 `3f94472` 的 `verify_node` 将共享 `unscrolled_rect` 直接与 AR-04 左下角原点真值比较。实际共享报告以父枢轴为原点，例如居中父框裁剪帧为 `(-266.666656,-150,533.333313,300)`，加上父框半宽、半高后得到规格的 `(-66.666656,0,533.333313,300)`。复现对照见 `ar04/frames.json` 和 `native-smoke-before-coordinate-fix.log`。定向脚本按夹具换算后通过，双端驱动需对适用夹具采用同一换算。
- 同提交 Release Editor／Player AR-01～08 全矩阵、相机和世界空间投影以及历史 PNG 等价交集成批次复验。输入、布局采样、渲染读回与写出错误均向 Player 退出码传递。
