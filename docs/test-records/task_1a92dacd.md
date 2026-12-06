# task_1a92dacd Canvas EventTrigger 首版规格

- 变更 `docs/designs/canvas-event-trigger-round3.md`，含命中与捕获取消、共享焦点、脚本槽派发、作者事务、存档与会话、ET-01～08、候选和证据要求。
- 快速校验使用 `python -B -` 读取规格，核对五节、ET-01～08 唯一且连续、三个本地规格链接存在、验收表列数一致，以及派发顺序、200 px 和共享候选路径均已纳入。退出码 `0`。
- 提交前执行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`，核对 Markdown 差异和暂存范围。
- 待执行 ET-01～08 程序定向验证、Editor Game／Player 共享 Release 对账、生产 Cook、宽栏／200 px 作者离屏走查。此轮为纯规格，未执行构建或运行验收，无本地运行产物。实施时关注既有控件单次消费、布局失效通知和停播快照，验收产物按执行单写入 `tmp/docs-artifacts/<任务ID>/`。
