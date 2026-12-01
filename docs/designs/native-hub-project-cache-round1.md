# Hub 工程缓存诊断与可恢复重建 · 第 1 轮接续大纲

制作人任务 `task_16d66ad1`。程序接续 `task_0076f346`，视觉接续 `task_f47f1395`。共同依据为 [系统规格](native-hub-project-cache.md)（`045fb06`）和 [编辑器规格](native-hub-project-cache-ue.md)（`2a5156a`）。

## 工作区核验

本节保留原接续轮现场。当前实现边界和验收派单见下方 `task_b6587aac`。

- 核验基线 `rewrite/v2@8670bf4f5bda98e233681e8d7cf474d2d07cc369`。`crates/me-project/src/paths.rs` 已提供 `Project::open`、工程路径身份和 `asset_mount`。`publish.rs` 有原子 RON 发布与内部独占重命名可复用。当前尚无缓存范围检查、缓存事务日志、工程级活动锁或缓存命令／界面验证入口。
- `crates/me-hub/src/launch_runner.rs` 的 `Attempt` 已在 Hub 状态目录串行化同工程启动，`read_report` 验证 Ready。复用 `crates/me-project/src/startup.rs` 的 `StartupReporter`／`LaunchReport` 及 `[Hub 模板]` 原验收候选 `ca2d348`（回执见 `docs/testing-batches.md` 的 `HUB-T10`）。新工程锁覆盖独立 Editor、Player 和 CLI 的缓存访问，Hub 子进程完成共享锁交接前保持握手保护。
- `crates/me-cli/src/cook.rs` 已有 `clean_cache_except_atlases` 与部分失败传播。按系统 §1.2.2、§3.2 补齐维护重建的完整图集代数清理和必需资产失败传播，并复核已合入的可选法线平面回退。Hub 复用 `projects_view.rs`、`detail_scroll.rs`、`path_fmt.rs`、`state/retry.rs` 及 `ui-selfcheck` 的既有输入、状态和诊断设施。

## 执行与验收

1. **缓存内核与工程锁。** 按系统 §1～3 交付 `me-project` 扫描、路径校验、活动锁和预写日志原语，接入 Hub `Attempt`、Editor、Player 与 CLI。统计四子类，检查无 Library 的旧工程时零写入。写入仅限同卷内受管 `Library/Cache` 与已确认事务残留。路径组件和递归条目遇重解析／链接即阻断。默认只读阻断，明确授权只限受管隔离缓存。持共享锁或遇外部文件句柄时零半删。Cook 子进程只在验证父事务占锁后使用委托，退出、取消或超时后排空句柄并核验新缓存，再提交或原子恢复。按包运行路径、锁、回滚与 Cook 的定向检查。
2. **Hub 接线与可执行夹具。** 按 UE §2～6 与系统 §2.3、§4.3，复用 UI 与 CLI 的共享事务，接入 `project cache-{inspect,clean,rebuild,recover}`、`--verify-hub-cache-ui`，落盘 `scripts/verify-hub-project-cache.ps1`。可与内核并行编写 UI 状态映射与测试驱动，联编时对实际报告和状态分支。缓存操作保持 `last_opened_at`，仅后续启动收到匹配 PID、角色、构建身份、工程与场景的 Ready 后更新原最近打开记录。缓存作业状态按工程隔离，过期异步结果不能覆盖当前工程。
3. **固定候选验证。** 独立 `candidate-validation` 单从同一集成提交构建一次 Release Hub／CLI／Editor／Player，使用系统 §4 的 `pwsh -NoProfile -File scripts/verify-hub-project-cache.ps1 -BinDir <候选目录>`。临时工程和 Hub `--state-dir` 均隔离。运行 HC-01～08、HCU-01～10，另对两次重建和重启恢复核验实际匹配 Ready。HC-02 路径断言同时验证工程根 `>=275`、最深图集页 `>=360` UTF-16 单元。HC-07 检查每个写操作前后受保护文件、路径、字节、只读属性、SHA-256、`.meta` GUID、外部诱饵与宿主状态；成功启动造成的 `last_opened_at` 更新在独立检查点记录。记录同一候选四程序指纹、命令、退出码和逐项结果到 `docs/testing-batches.md`，仅保留精简回执和证据索引，按 §4.1 清理验证副本。
4. **视觉 `task_f47f1395`。** 用固定 Hub 与隔离工程分别验证范围提示、确认与取消、锁定和释放、失败恢复、窄窗键盘及长路径。引用同候选 HC／HCU 与 Ready 回执。`HCU-DESK-01` 的资源管理器跳转、真实窗口持锁与混合 DPI 如实登记实测或待测。

## 制作人任务 `task_b6587aac` · 当前交接

接续 `task_0076f346`，核验点为 `rewrite/v2@f48984e`。复用 `Project::open` 的工程身份、`publish.rs` 的原子发布、`StartupReporter`／`LaunchReport` 与 Hub `Attempt::read_report`。`ca2d348` 已在主线，匹配 Ready 口径引用 [测试台账](../testing-batches.md) 的 HUB-T10。当前仍需缓存事务、工程活动锁、入口及验收驱动。

1. **受管写入。** 依据系统 §1～3，以工程根为锚，仅在同卷维护 `Library/Cache`、受验证的事务隔离区和规格列出的锁／日志控制项。四子类与回收总量对账。旧工程只读扫描保持零写入。保护资产和侧车、工程配置、用户布局、`Library/WebCache` 及其他非受管目录。路径组件与递归条目遇重解析点或链接即阻断。只读授权限定受管隔离数据。共享锁和外部句柄冲突均须在删除前阻断，受管原树完整保留。
2. **锁、取消与恢复。** Hub `Attempt` 在启动前拿共享工程锁，Editor／Player 挂载缓存前拿自身锁；Hub 核验子进程的 Ready 后释放握手锁，子进程保持锁至退出。维护和外部 `cook --clean` 使用排他锁；维护 Cook 验证父事务持锁身份后按委托执行。完整重建先隔离整个桌面缓存及旧图集代数，再 Cook 并校验新缓存，保持独立 `cook --clean` 既有行为。失败、取消或超时先终止并等待子进程释放句柄，再清理半成品并原位恢复旧缓存。按系统 §3.3 验证四种重启形态，唯有可确认完整的隔离树允许回滚。
3. **入口与夹具并行。** 主程序收口共享事务、四端锁、Hub／CLI 的 `project cache-{inspect,clean,rebuild,recover}`、每工程状态和 `--verify-hub-cache-ui`。Hub 写操作与同工程启动握手互斥，其他工程可继续操作，过期扫描不得回填当前工程。QA 可按系统 §4.1～4.3 和 UE §6 先编写 `scripts/verify-hub-project-cache.ps1` 及隔离夹具，联调使用真实四程序。Cache 操作期间 `last_opened_at` 恒等；后续启动收到匹配协议、PID、角色、引擎／构建身份、工程根和场景的 Ready 后才更新最近打开时间。
4. **同一固定候选。** 实现与夹具就绪后由独立 QA 候选单一次构建 Release Hub／CLI／Editor／Player，跑 HC-01～08、HCU-01～10 和相关跨包回归。HC-02 分别量工程根 ≥275、最深图集页 ≥360 UTF-16 单元，连续两次重建。HC-07 逐操作比对受保护清单、相对路径、长度、只读位、SHA-256 和侧车 GUID，并核对外部诱饵与宿主状态。将取消／超时、重启恢复、再次重建、匹配 Ready 与其前后时间戳独立留证，候选和结果登记 `docs/testing-batches.md`。向 `task_f47f1395` 交付同一 Hub、启动命令、隔离工程复现方法和重建后 Ready 回执。原生走查按 UE §6 回填 HCU 与 HCU-DESK-01。

本轮核验主线 Ready 合入关系、握手字段和系统 §4.3 的参考脚本语法。缓存写入、四程序候选和原生操作待派单执行。

## 原接续轮检查

`python -B scripts/check-arch.py` 退出 `0`，23 个 crate、17 项文件尺寸软告警。系统 §4.3 PowerShell 参考脚本通过 AST 语法解析，未发起缓存操作。旧 Ready 候选 `ca2d348` 祖先检查退出 `0`。本轮完成接续大纲与静态核对，缓存功能实跑、匹配 Ready 复验及原生走查待固定候选执行。
