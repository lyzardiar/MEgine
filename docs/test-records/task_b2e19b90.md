# Canvas Scrollbar｜回放倍率与取消断言

## 变更与根因

- `crates/me-editor/src/headless_screen_reader.rs` 为无头回放增加可选 `--canvas-screen-reader-render-scale`，在首次 Game 布局前设置渲染倍率。Scrollbar 驱动传入 `1`，两端回放均从 DPI `1` 开始。原回执中 Editor 使用默认 `1.25`，把 `400×300` 槽位放大到了 `500×375`。
- `scripts/verify-canvas-scrollbar.py` 对每帧校验实际目标和 DPI。失效帧要求一条 `ReceiverInvalid` Cancel。随后被消费的 `Release(Left)` 要求无命中、无接收者、无捕获、无点击、无变更和无额外取消。后续未配对的松手可命中轨道，计数仍为零。
- 依据每轴的内容和视口尺寸识别重算。SB-03 中纵向偏移从 `150` 重算为 `75`，进度真值仍是 `0.5`，按 `1e-5` 对账。几何沿用 `0.01 px`，两端各自未变轴和事件计数逐样本精确比较。零溢出后清除纵条焦点，轨道仍可命中且产生零调整。

## 已复核的上游证据

上游 `release-37754ed/runtime-direct/receipt.json` 退出 `1`，SHA-256 `49ebb164296af98f4b12a25236d1d12a023fd9824cb8e053b2cc5d4a10af20b0`。原生子进程退出 `0`。SB-01、03、05 的 Editor 首样本报告 `500×375`，SB-03／05 的 Player 在迟到松手处遇到错误的 Cancel 断言。原 SB-03 Editor 纵向 `normalized_position` 在尺寸重算时从 `0.4999999106` 变为 `0.4999997914`，差约 `1.19e-7`。

`python -B tmp/docs-artifacts/canvas-scrollbar/task_b2e19b90/assertion-check.py <上游 runtime-direct 目录>` 退出 `0`。修正后的断言通过六份冻结 Player 报告，允许尺寸重算产生的容差内 Y 轴差异持续到后续对账，并拒绝十组刻意构造的失败。原始结果保存在同目录的 `assertion-check.log`。

## 复跑命令

从任务工作树根目录运行。指定冻结候选时，将最后一条命令的 `--editor`、`--player`、`--commit` 替换为 `--candidate <candidate.json>`，并使用新的输出目录。

```powershell
cargo build -p me-editor -p me-player --bins --message-format=short
crew-build -- python -B scripts/verify-canvas-scrollbar.py --editor "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --player "$env:CARGO_TARGET_DIR/debug/me-player.exe" --commit (git rev-parse HEAD) --case SB-01 --case SB-03 --case SB-05 --output tmp/docs-artifacts/canvas-scrollbar/task_b2e19b90/recheck
```

## 待批次验证

同一冻结 Release 双端的 SB-02、SB-04、SB-06、SB-07 全量以及 SB-08 进入 QA 批次。本单改动共用无头 Editor 回放和 Scrollbar 对账，批次同时保留默认倍率下的既有屏幕阅读器回归。
