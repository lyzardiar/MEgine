# subtask_5a45ff01 动画事件 WebGPU 验收

- 验证范围：`docs/designs/animation-clip-events.md` §1.4 WebGPU 生产闭包、构建预检及无头浏览器实际事件派发；无产品代码修改。
- 固定源码 `e289dba195f960258453a41a5c92a13ebc9c58b0`，夹具 `2b0d06ec2019987efa74691c69a4c0ee3c5efb68`。Release CLI SHA-256 `2964fa0bfd0a2ced649714f16c3fe4bab28272d83f33b0cb47bf4ed5cfcedff6`；候选清单 SHA-256 `f8d04ba76f81134bd3fdbf97ec35b035e0c7183b62a42e1865801ddf19e6bd9a`。
- 命令：`crew-build -- pwsh -NoProfile -File G:/work/github/MEgine/tmp/docs-artifacts/task_e07fc2c2/e289dba/run-suite.ps1 webgpu`，退出码 0。脚本内部以受管队列调用冻结 CLI 构建 `web-wasm --release`，使用无头 Edge 158.0.4370.45。
- 首次以 `powershell -NoProfile -ExecutionPolicy Bypass` 执行同一脚本退出 1：该环境无法识别 `Get-FileHash`，在预检中止；改用 PowerShell 7 重跑通过。
- 正向构建退出 0；生产闭包及清单校验通过，回执逐文件记录 28 项字节数和 BLAKE3。`mengine-web-manifest.json` 7990 字节，BLAKE3 `2bf9a01382a2a1738bd5d42fdd10f5d8e88b38b3c677aeb6629f4a729d1cc4b7`，SHA-256 `73cdd347f69e20a80e2919dee71f3a7a895e72241fda16c97c1c67a413e91bef`。
- 缺失 Clip、Controller、Controller 状态 Clip、源 Sprite，以及 Clip 坏头、坏 RON：六项分别退出 3，均无发布目录。非法单事件容错、槽位未绑定、目标无脚本：三项分别退出 0，生成发布目录。
- 浏览器 Ready，退出 0。F00、F01、F14、F15、F16、F29、F30、F31、F59、F60、F61 累计实测/预期事件数依次为 1/1、1/1、1/1、3/3、3/3、3/3、4/4、4/4、4/4、5/5、5/5；F60 预期派发 5、提交 5、回滚 0、跳过 0、告警 0。
- 原始回执及逐项日志：`G:/work/github/MEgine/tmp/docs-artifacts/task_e07fc2c2/e289dba/webgpu/receipt.json`、同目录各用例 `build.log`，浏览器 `forward/launch.json`、`channels.json`、`F*.json`、`browser.log`；驱动日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_e07fc2c2/e289dba/webgpu-driver.log`。回执 SHA-256 `d418ae1c99b00bd11d166895cb0d454c1d9f1844a7efd8745d79cdc1232ffa94`。
- 待测项：本子任务范围内无。风险：此结论仅覆盖指定夹具、候选及无头 Edge 环境。
