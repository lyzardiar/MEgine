# task_5fbf341e · 2D CPU 粒子逐粒子拖尾规格

## 变更与验证范围

- 新增 [逐粒子拖尾规格](../designs/particles-2d-trails.md)，按 [2D CPU 粒子基准](../designs/particles-2d.md) 和 `274c9db` 的模拟、渲染及场景格式核对。
- 验收范围为 PT2-01～PT2-07，覆盖固定种子、静止、距离等值、模拟空间、死亡及复用、预算边界、暂停重播、旧档关闭、着色及排序。

## 本次快速检查

- 暂存差异以 `git diff --cached --check` 校验，并用 `git diff --cached --name-status -- docs` 确认交付范围。两条命令退出码均为 `0`。
- 以 `python -` 执行规格快检，退出码 `0`。解析规格中的 10 个相对文件链接，确认 PT2-01～PT2-07 连续。按基础规格 PCG 公式复算 seed 7 的速度槽以及 F1～F4 坐标。用线性转 sRGB 公式核对输出通道 `97,135,137,188`，并按 3 点会话上限复算 F1～F4 总点数 `2,3,3,2` 和累计拒绝数 `0,1,2,2`。

## 待实现后离屏验证

实现候选使用 Editor `--nographics --verify-particles-2d <输出目录>` 和 Player `--headless-capture <PNG> --frames N` 的粒子验证流程，按规格第 4 节扩展夹具和记录字段。本任务为纯规格，编译、运行时状态及像素回归均未执行。需在实现候选上核对二进制迁移和色带／本体交错。运行产物本轮无，后续原始证据写入 `tmp/docs-artifacts/task_5fbf341e/`。
