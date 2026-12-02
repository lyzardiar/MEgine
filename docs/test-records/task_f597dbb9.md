# task_f597dbb9 · Hub 离线安装 HI-01／02 补验
## 返工复审与交接

**HI-01／02 整体验收未通过。** 真实界面选 B、独立进程记忆和错选阻断通过。断网门禁仍失败。向 `task_43064184` 交付统一索引 `hi01-02-retest/handoff-task_f597dbb9.json`，SHA-256 `db2e62d839092cc88afb285cc1033c27f9bdc40c21eab4f79c0364ff89b4a700`。候选、原始索引与既有普通进程证据保持原字节。

| 补验项 | 实际结果 |
| --- | --- |
| 断网与受限身份的本地操作 | 同一 HTTP 见证地址在容器外前后均为 HTTP 200、退出 0，零网络能力 AppContainer 内超时、退出 28。同一 AppContainer 创建、写入、读取并重命名模拟暂存目录，退出 0。冻结 Hub 在映射的隔离根执行 `engine recover` 退出 0。见 `hi01-02-retest/run-3027a1fc/receipt.json`。 |
| A／B 断网导入 | 从已真实登记旧安装和三个工程的普通进程目录复制登记快照，Hub 以同一个零能力容器分别导入 A／B。两包识别了各自构建和载荷指纹，在 `Extracting` 解析暂存根时均返回 `EnginePackagePathInvalid`（Windows 错误 5），各退出 4，均报告 `RemovedStaging`。登记文件、三个工程清单原字节、最近时间和旧载荷指纹均保持。普通进程原回执的 A／B `Installed`（各退出 0）、独立目录和 A／旧载荷对账继续有效。 |
| 未锁工程真实界面选 B 与跨进程重开 | 使用普通进程已验真的 A／B 安装，在新状态目录登记三个工程。选版前省略 `--engine` 返回 `SelectEngine`、退出 4。冻结 Hub 在独立 Windows 桌面用键盘选择 B 并持久化，界面进程退出 0。选版未创建启动尝试，三个最近时间保持 `None`。新 Hub 进程执行 `project open <Unlocked> --target editor --headless` 并省略 `--engine`，报告和后台结果的 PID 65620、Editor、工程、默认场景和 B 身份匹配，退出 0。仅 Unlocked 的最近时间变成 `Some(1796232798339)`，三个清单原字节一致。 |
| 锁定工程显式错选 | `project open <LockA> --target editor --engine <B> --headless` 返回 `VersionMismatch`、退出 4。尝试目录数保持，三个工程清单和最近时间保持。 |

以候选目录内的 `hi01-02-retest/` 为证据根。断网复现命令为 `python -B <证据根>/verify-offline-with-control-state.py <QA 工作树绝对路径>`，驱动退出 1。界面回放使用 `hidden-hub-ui-v5.py`，启动参数、定向按键、离屏帧和桌面证明见 `ui-ab-retest/desktop-selection/hub-ui-desktop.json`。独立命令、退出码、状态快照与 Ready 原件见 `ui-ab-retest/`，原始运行由 `python -B <证据根>/verify-ui-ab.py check-existing-reopen` 复核，退出 0。最后运行 `python -B <证据根>/index-rework.py` 交叉核对原回执、断网失败前后字节和 UI 结果，退出 0。

早期界面探测的 Python 启动器未应用私有桌面参数，进程可能出现在默认桌面，探测期间未发送键鼠。正式回放改用原生 CreateProcess 并验证窗体属于私有桌面，输入桌面始终为 Default。业务源码和冻结产物保持原样。

## 上轮原始结论
**验收未通过。** 零网络能力的 AppContainer 中 A／B 导入均因安装目录访问被拒而退出 `4`。普通进程对照通过导入、匹配 Ready、错版阻断和最近时间对账。CLI 用显式 B 成功启动后，无参重开仍返回 `SelectEngine`。真实 A／B 界面选版后跨进程无参重开的链路仍缺证据。

## 候选与复跑

- 按 [离线安装规格 §5](../designs/native-hub-offline-engine-install.md#5-固定候选验收) 和 [Hub 启动规格 §4.2～5](../designs/native-hub-project-launch.md#42-安装注册与匹配) 复用指定 Windows x64 MSVC Release `fce6b82ec71133391835b1dc43b04ca6975a8e42`。构建前后该提交源码树和干净状态一致。复算冻结提交的锁文件、工作区清单、两份构建日志、所有冻结角色与 A／B 包及其包清单。锁定离线、ThinLTO、16 codegen units、Rust／Cargo 1.100.1，A／B 注入各自构建 ID。当前检出 `b8e8205` 干净，已记录与冻结提交的差异，本轮判定限定于指定候选。
- 共用目录 `G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/hub-offline-install/task_43064184/release-fce6b82`。复跑命令为 `python -B <共用目录>/hi01-02-retest/verify-hi01-02.py <QA 工作树绝对路径>`，普通进程对照加 `--control`。两轮驱动都退出 `1`。Hub 从无关目录启动，传独立 `--state-dir`。逐命令 argv、cwd、退出码、清单及状态指纹、子进程 Ready／Failed 原件和抓帧摘要在 `hi01-02-retest/receipt.json` 下索引。索引 SHA-256 为 `f1e4d67dd70e68b43b6c69ecadff511502282adb974ed1d5e51a04837297986b`。

| 冻结产物 | 路径或回执字段 | SHA-256 |
| --- | --- | --- |
| 候选清单 | `candidate.json` | `b340cb4dd59d24b93e755673e6fefcd60a5b96192bae1576950be7cc838c9c17` |
| Hub | `candidate.json#hub.path` | `15fc218b6e7d4224221ed22ba6baec75e3474cc63f1f7050249547b635067bb2` |
| 包 A | `packages/A.me-engine.zip` | `af4fb490519a6f27fd7c62ee89df64957d64d85ace0a6525b69d713cb94881db` |
| 包 B | `packages/B.me-engine.zip` | `ff94e7667926c072c3d050024b63b781771ab406ecf90bbf63330fd99b4ad1e9` |

## 逐项判定

| 验收项 | 实测 |
| --- | --- |
| HI-01／02 断网 | 同一 HTTP 见证端点容器外两次返回 HTTP 200、退出 `0`，容器内 HTTP 000、连接超时、退出 `28`。各 Hub 进程启动前核对 AppContainer 令牌及能力数 `0`。A／B 均识别出包身份和载荷指纹，在 `Extracting` 阶段访问 `state/engines/.offline-install` 被 Windows 以错误 `5` 拒绝，Hub 返回 `EngineInstallRecoveryRequired`、退出 `4`。临时 AppContainer 清理返回 `0`。 |
| HI-01／02 导入与锁定启动，普通进程 | A／B 各返回 `Installed`、退出 `0`。安装目录独立，四份包内文件指纹及三角色自报身份匹配，旧安装及 A 的载荷保持。锁 A、锁 B 的 Editor／Player 均报告匹配的项目、角色、构建、场景及 Ready，Hub 均退出 `0`，两次 Player 保存了离屏 PNG。 |
| HI-02 未锁工程选版，普通进程 | 直接打开返回 `SelectEngine`、退出 `4`，候选包含 A／B。显式 B 启动 Ready、退出 `0`，随后省略 `--engine` 仍返回 `SelectEngine`、退出 `4`，状态的 `engine` 字段保持 `None`。在独立状态中用测试夹具写入 B 绑定后，无参启动 Player 命中 B，Ready、退出 `0`。冻结 Hub 离屏自测的 HP-04 在既有安装的夹具中通过真实界面绑定与 Retry；该自测整体因 HP-05 跳过 `ProjMenuReveal_0` 退出 `3`。 |
| HI-02 锁定错选与子进程失败，普通进程 | 锁 A 显式传 B 返回 `VersionMismatch`、退出 `4`，无启动目录且状态原字节不变。以损坏场景启动锁 A 的 Editor 返回 `SceneLoadFailed`、退出 `5`，保留结构化失败回执，状态原字节不变。 |
| 工程清单和最近时间，普通进程 | 每步前后直接比较三个 `meproject.ron` 原始字节，全部相同。两次导入、候选提示、错选及子进程失败都保持 `last_opened_at`。六次匹配 Ready 且 Hub 退出 `0` 的后台启动仅推进目标工程的最近时间。 |

主要风险为断网安装尚未成功，且独立的 A／B UI 选版到跨进程无参重开仍需用真实输入补齐。交付变更仅为本记录，原始证据索引为 `hi01-02-retest/receipt.json`，普通进程和断网证据目录分别为 `run-f229d965`、`run-baae254e`。
