# task_42fa76f2 · Inspector 通用控件实机基线

正式变更为 `docs/designs/inspector-shared-controls.md`。基线复用共享 QA Editor `c3a8a1b5778f799cfa8e289461358f918bc56848`，实算 SHA-256 `c9b5b9b50385339d677507963fd64475b25f21f79b97b3d32bc1f2e8190cd8b9`，匹配候选清单。

| 范围 | 执行命令 | 实际结果 |
| --- | --- | --- |
| 候选身份 | `Get-FileHash $editor -Algorithm SHA256`、`& $editor --engine-info` | 指纹匹配，Editor x86_64，退出 `0`。 |
| 三样本两档，以及 Sprite 缺图和停用副本 | 设计文档的 `--nographics --capture-editor` 矩阵 | 10 张原图，全部退出 `0`。能复现 200 px 下 Transform 轴值不可见、Sprite 排序标签省略。 |
| 分隔条与输入框边线采样 | `python tmp/docs-artifacts/task_42fa76f2/measure-captures.py` | 退出 `0`，10 张图的宽度判为 368／200 px，测量 JSON SHA-256 `a66a5d0d8fac0bf5059024629790ca3c4477b7a907de207e5e9c908a784164a7`。 |
| Prewarm 可用与禁用外观 | 两档分别抓帧 `prewarm-enabled` 和 `prewarm-disabled` 两个副本，再执行 `python tmp/docs-artifacts/task_42fa76f2/measure-prewarm.py` | 4 张原图与采样脚本均退出 `0`。两档各自的勾选框取样区均为 0 像素差。测量 JSON SHA-256 `1e04324d44ece1ac293505ee8c74c4a8a6bb2903381d856df9847651ebdcaf69`。 |
| 粒子原生回放 | `& $editor --nographics --verify-particles-2d-narrow <新证据目录>` | 27 通过、3 失败，退出 `1`。三次 Prewarm 命中矩形及纵向顺序联合门禁失败。Burst 错误和草稿保留、Tab／Shift+Tab、曲线弹层在 358／200 px 内容区均通过。 |
| Prefab 正对照 | `& $editor --nographics --verify-prefab-overrides <新证据目录>` | 50 通过，退出 `0`。包括 Transform 三轴尺寸、Sprite 颜色及排序命中和 Prefab 焦点路线。报告 SHA-256 `d2e6ce75cf56d560aa3f67b2201c0c97006d843e8579a4b97354386db4e8b6c0`。 |
| 普通 Transform 对照 | `& $editor --nographics --verify-relative-joint-2d-ui <报告路径> --relative-joint-project <QA 相对关节夹具>` | 14 通过、0 失败，退出 `0`。`RJ-UE-04` 在 360／200 px 命中 Static Pivot 的 Position X，确认、Undo、Redo 均成功。报告 SHA-256 `d3d7856afa6aebca815ac2a515fdfc97add613432a3b9fde60db3b8cba65acdb`，内含候选可执行文件哈希。夹具使用 `tmp/docs-artifacts/task_cb831a8c/d71eb17/rj/author/`。 |
| Sprite 样本编辑对照 | `& $editor --nographics --verify-sprite-normal-2d <Sprite UI 夹具目录> --sprite-normal-2d-probe ui` | 5 通过、1 失败，退出 `1`。360 px 的 `GemWest_FlipX` Normal Scale 取消、提交、Undo 和 Redo 通过。独立夹具未导入上次 Atlas 产物，`NL-01 / NL-11` 在 Atlas 检查停止。该项无 Sprite 200 px 交互结论。报告 `sprite-ui-control/summary.json` SHA-256 `dabd287e76a6908d2c5c02f769cb3211b899b1965194e2cf195afd18cbbc60bd`。 |
| 普通实体源码探针 | `cargo test --locked -p me-editor --bin me-editor inspector_shared_controls_observations -- --nocapture` | 源码 `84ec4b3` 的首次运行在 `me-render` 编译阶段报 `E0425`，退出 `101`，测试体未执行。共享队列重试在编译前取消，进程退出 `-1`。探针临时引用和复现步骤见规格。`source-probe.log` SHA-256 `06854099d4ff99032caf29589662cb4b092912561c01206ec7b470185a5ec8ca`。`source-probe-retry.log` SHA-256 `7034e40f353cf8b64cb45ecb07c0af132b610f945d9622b86e106674b6dc32a7`。 |
| Unity 语义参考 | 读取本机 `Unity.exe` ProductVersion 并请求四个 Unity 2022.3 官方手册页面 | 版本 `2022.3.62f3c1_1623fc0bbb97`，四个 HTTP `200`，手册文件与指纹入本地证据。 |

原始本地产物已存入主仓的 `tmp/docs-artifacts/task_42fa76f2/`。完整基线含 14 张原图，两份测量清单的 PNG 哈希逐项一致。下一批验证以整改候选重跑 INS-01 至 INS-07，使用普通实体、Prefab 正对照和两档粒子状态。Prewarm 门禁失败已登记在 INS-04。普通实体完整键盘、折叠和非法草稿路线见规格末尾的复验范围。开发风险集中在切换布局后保留焦点 ID、脚本化折叠的焦点回退，以及变更时保持现有 Undo 边界。
