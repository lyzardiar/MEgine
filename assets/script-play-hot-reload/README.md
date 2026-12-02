# 组件脚本热重载固定夹具

按 [事务式热重载规格](../../docs/designs/script-play-hot-reload.md) 第 4 节执行。逐步预期见 [HR-01～06 真值](hr-truth.json)。夹具只记录期望，候选实测回执写入 `tmp/docs-artifacts/`。

## 隔离工程

从仓库根目录执行。每个独立分支调用一次 `stage`，随后按用例从 F0 回放到分支点。同一会话期间保持 `$project` 不变。

```powershell
$fixture = 'scripts/stage-script-play-hot-reload.py'
$project = python -B $fixture stage
python -B $fixture fingerprint $project
# 在指定固定步之间执行。以下以 Rev2 为例。
python -B $fixture edit $project rev2
```

`$project` 包含根部 `meproject.ron` 和 `assets/script-play-hot-reload/`。启动场景为 `assets/script-play-hot-reload/scenes/Main.mscene.ron`。`edit` 只接受 `stage` 生成的工程，返回脚本、侧车及清单的合成 SHA-256，用于对账磁盘输入。回执同时记录引擎实际读取的快照指纹。编辑保持既有 GUID。移动 `step.ts` 时保留原侧车。

## 观测约定

- `HR fixed` 可按槽读出活动源码修订、保留计数、作者字段，以及 A 的 X 和 B 看到的共享增量。A、B 的 `unlisted` 与 `module` 揭示未声明实例状态和模块变量的重置。生成回执时另记录引擎槽代际 ID 和状态，修订号 Rev2 与引擎代际 ID 分别对账。
- `HR life` 按槽、修订及钩子计数。Awake 带初始化前的保留计数。场景的层级顺序为 A、B、U。该顺序使失败分支先进入 A 的 `onStart`，再进入 B 的 `onStart`。Stop 的正常退出计数单独记账。
- 对照作者场景字段、世界位置、请求与诊断队列、动画时钟及扫掠游标。动画播放器绑定槽 0 解析到宿主 A，事件仅派发到该实体唯一的组件槽 11。用 `HR event` 和动画观察器核对身份、顺序、次数、槽及修订。
- 各 F 后的断言在该生产固定步完成、动画事件派发后读取。保持在两个固定步之间时可送达稳定快照，随后由正常运行的固定步驱动换代。基线探针可确认加载与事件，HR 提交应使用候选的正常固定步门控。失败重复通知用于核对告警去重。

## 操作顺序

| 用例 | 操作 |
| --- | --- |
| HR-01 | Rev1 推进到 F2，运行 `rev2`；确认候选就绪，F3 正常推进。新代 Awake／Enable／Start 各一次，A、B 的旧代 Disable／Destroy 各一次，U 无换代。 |
| HR-02 | 各回放 HR-01 至 F3，再分别执行 `syntax-error`、`init-throws`、`replay-rejected`。后两支中 A 暂存位置 `[999,999,999]` 与日志，B 抛错或请求重播 A 的动画。每支 F4 核对整组回滚、B/U 继续运行、生命周期日志和动画请求零泄漏。包含一次同指纹重复通知。 |
| HR-03 | 从 HR-02 各失败分支 F4 执行 `rev3-save-storm`。该操作恢复 A/B 源文件，依次写入增量 20、50、100、100。期间保持固定步不推进，待最终稳定快照可提交后推进 F5。旧诊断转已恢复，A、B 只换代一次。 |
| HR-04 | 独立对照分三支。① `rev2` 只替换 `step.ts`，A/B 在 F3 同步换代。② F2 后执行 `delete-step`，F3 保留 Rev1。执行 `move-back` 恢复同字节，F4 仍保留原代；随后 `add-dependency`，F5 同批看到新 `extra.ts` 和 `step.ts`。另可从干净 F2 直接运行 `add-dependency`，F3 应得到 HR-01 真值。③ Play 前执行 `legacy`，使 A 的模块图连接到合法的全局入口。F2 后执行 `rev2`，F3 仍运行旧组并显示停止后生效。 |
| HR-05 | 用 HR-01 跑 F2/F3，另建 Rev1 无改动对照。核对两个事件的序号、刻度、索引及槽，允许回调修订按真值变化。比较同一固定步的动画时钟、扫掠游标和累计派发，不应因换代或 HR-02 三种故障增加触发。 |
| HR-06 | 启用 DAP，以 `B.ts` 的 `HR_DAP_B` 行 14 为原始源断点，F1 放行，F2 命中后执行 `rev2-dap`。记录旧帧、`this.counter=1`、`this.speed=7` 和 Pending，单步仍为 Rev1。继续退出 F2 的回调栈后，在 F3 正常固定步换代。B 的同路径原行 14 仍有可执行位置，应在新 SourceMap 下验证并命中。将断点更新至新标记行 16，可再次核对新局部变量和源位置。若另测普通暂停的手动 Step，应单列旧代步并按实际插入步数加算。 |

HR-06 的 Stop 分支应在进入 Play 前选中 A，并记下脏标及撤销／重做历史。重建 F2 Pending 后直接 Stop，录下零提交、作者位置与字段、选中项及历史；保留磁盘 `rev2-dap` 文件后重进 Play。新会话 Awake 的三个 counter 都为 0，首步 A 的 X 为 10。
