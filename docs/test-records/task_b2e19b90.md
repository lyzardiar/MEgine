# Canvas Scrollbar｜回放倍率与取消断言

## 变更与根因

- `crates/me-editor/src/headless_screen_reader.rs` 为无头回放增加可选 `--canvas-screen-reader-render-scale`，在首次 Game 布局前设置渲染倍率。Scrollbar 驱动传入 `1`，两端回放均从 DPI `1` 开始。原回执中 Editor 使用默认 `1.25`，把 `400×300` 槽位放大到了 `500×375`。
- `scripts/verify-canvas-scrollbar.py` 对每帧校验实际目标和 DPI。失效帧要求一条 `ReceiverInvalid` Cancel。随后被消费的 `Release(Left)` 要求无命中、无接收者、无捕获、无点击、无变更和无额外取消。后续未配对的松手可命中轨道，计数仍为零。
- 依据每轴的内容和视口尺寸识别重算。SB-03 中纵向偏移从 `150` 重算为 `75`，进度真值仍是 `0.5`，按 `1e-5` 对账。几何沿用 `0.01 px`，两端各自未变轴和事件计数逐样本精确比较。零溢出后清除纵条焦点，轨道仍可命中且产生零调整。

## 已复核的上游证据

上游 `release-37754ed/runtime-direct/receipt.json` 退出 `1`，SHA-256 `49ebb164296af98f4b12a25236d1d12a023fd9824cb8e053b2cc5d4a10af20b0`。原生子进程退出 `0`。SB-01、03、05 的 Editor 首样本报告 `500×375`，SB-03／05 的 Player 在迟到松手处遇到错误的 Cancel 断言。原 SB-03 Editor 纵向 `normalized_position` 在尺寸重算时从 `0.4999999106` 变为 `0.4999997914`，差约 `1.19e-7`。

用 `crew-build -- python -B <task_e7783d35 工作树>/scripts/verify-canvas-scrollbar.py --candidate <release-37754ed>/candidate.json --case SB-01 --case SB-03 --case SB-05 --output <新目录>` 重新运行与冻结清单指纹一致的历史驱动。13 次原生子进程均退出 `0`，旧驱动复现上述失败并退出 `1`。复现回执位于 `frozen-repro/receipt.json`，SHA-256 `4f65dcda48f510f365c64be4f5ad7bfdd92bf8bca8056f962ad3ccca3eab3c6c`。

`python -B tmp/docs-artifacts/canvas-scrollbar/task_b2e19b90/assertion-check.py <上游 runtime-direct 目录>` 退出 `0`。修正后的断言通过六份冻结 Player 报告，允许尺寸重算产生的容差内 Y 轴差异持续到后续对账，并拒绝十组刻意构造的失败。原始结果保存在同目录的 `assertion-check.log`。

## 本次定向实跑

源码提交 `7cf10bf71d6af2196bf3c23696a48cd63f6ed760` 的双端 Debug 构建退出 `0`。SB-01、03、05 的六组双端对账及既有 SB-05／07 作者态探针均通过。定向驱动、13 次原生进程及回执审计均退出 `0`。

| 取证项 | 实测 |
| --- | --- |
| 目标尺寸 | 98 个运行样本的实际槽位和目标均为 `400×300`，DPI 均为 `1`。 |
| SB-01 | 横、纵中点各产生一次轨道变更，进度 `0.5`，另一轴精确核对。 |
| SB-03／05 | 尺寸修改、停用和删除覆盖两端共八组失效，每组一条 `ReceiverInvalid`。迟到的 `Release(Left)` 被消费，点击、变更、额外取消均为 `0`。 |
| SB-03 尺寸与恢复 | RectTransform 和 ContentSizeFitter 两种驱动在内容高度 `250` 时，双端 `offset_y=75`、`normalized_y=0.5`、纵条 `progress=0.5`。零溢出和恢复后的断言也通过。 |

工作树和主工作区均保存 `tmp/docs-artifacts/canvas-scrollbar/task_b2e19b90/` 下的原始证据。`fixed-debug/receipt.json` 记录逐进程 argv、退出码及报告指纹，SHA-256 `4a9fed17b063f1cfe1f7612f0bd15d1f757f92d77d1d28bac541d9e0d57b8a40`。`audit-result.json` 的 SHA-256 为 `4c07dae8364efa1dcd9b5cd403d7320b09d8a146cc636e1d53e1380a69223ae8`。

## 复跑命令

从任务工作树根目录运行。指定冻结候选时，将最后一条命令的 `--editor`、`--player`、`--commit` 替换为 `--candidate <candidate.json>`，并使用新的输出目录。

```powershell
cargo build -p me-editor -p me-player --bins --message-format=short
$commit = git rev-parse HEAD
crew-build -- python -B scripts/verify-canvas-scrollbar.py --editor "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --player "$env:CARGO_TARGET_DIR/debug/me-player.exe" --commit $commit --case SB-01 --case SB-03 --case SB-05 --output tmp/docs-artifacts/canvas-scrollbar/task_b2e19b90/recheck
```

本次实跑传入上述源码提交及 `--output tmp/docs-artifacts/canvas-scrollbar/task_b2e19b90/fixed-debug`。回执审计命令为 `python -B tmp/docs-artifacts/canvas-scrollbar/task_b2e19b90/audit-result.py tmp/docs-artifacts/canvas-scrollbar/task_b2e19b90`。

## 待批次验证

SB-01～08 在同一冻结 Release 双端进入 QA 批次。回放入口同时供其他屏幕阅读器夹具使用，批次覆盖默认倍率下的既有屏幕阅读器行为。
