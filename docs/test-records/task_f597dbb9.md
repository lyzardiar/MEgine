# task_f597dbb9 · Hub 离线安装 HI-01／02 补验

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
