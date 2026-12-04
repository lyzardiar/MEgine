# task_e2171de3 · SW-05 共享 Release 复验

## 当前结果

未完成：截至本次记录，修复已合入 `c85ba264d8d3ca360a6eb38182b25df5a13e24cd`，源码树 `3c73cbd44a7a4fa39e79888dec5fd797477c4e01`；共享候选目录未发现该源码树的清单。`cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli` 已提交受管队列，等待约 20 分钟未开始，随后取消，退出码 1；没有候选清单和二进制指纹。旧候选 `92e9e49` 不含本次修复，不能替代复验。已有 SW-01～05 原候选结果见 `task_898e2a3c.md`，不推广到本提交。

## 证据缺口

`crates/me-editor/src/headless_skinning_2d/swap.rs` 的 `play` 当前只对 F0、F15、F16 记录组根和成员 Inspector；F14 排队只采集成员，第二次 Play 只记录 `restart` 状态，没有 F0 Inspector 抓帧。现有回放未提供完整双向焦点链、Stop 落点和按钮子节点命中证据。窄栏 F16 两个拒绝区域需要先滚入视口再分别抓帧，不能把视口外坐标当作视觉通过。相关规格见 `docs/designs/sprite-skinning-2d-part-swap-ue.md` §5，原缺口见 `docs/test-records/task_657f81f8.md`。

## 后续复现

冻结含修复的同批 Release Editor／Player／CLI，记录源码、锁文件、目标、候选及夹具 SHA-256；按规格补齐上述探针与两档抓帧，记录命令、退出码、日志和 `tmp/docs-artifacts/` 路径，再通知 `task_657f81f8` 使用同一 Editor 视觉复审。两处修复现有 Debug 定向结果见 `task_afbade2f.md`，不视为 Release 复验。

