# task_2d60bbd5 · 多边形碰撞体双端验收驱动

以 `1da0e0a` 的 `scripts/verify-polygon-collider-2d.py` 为基线恢复并更新驱动。先跑 Editor 主档和窄档，验证主档 PC-07 作者回执及保存件 SHA-256 后显式传给 Player。主档宿主失败或保存件缺失时跳过 Player，收敛为失败回执。

## 判定与证据

- PC-01～05、PC-07～08 消费两份 Editor 运行态回执和 Player 运行态回执。PC-03、06、07 同时检查两档作者回执及必需 PNG。保留宿主命令、退出码、日志、报告及夹具 SHA-256。候选清单、双端二进制、历史夹具及 Git 构建输入在取证前后对账。
- PC-07 比较 Player 实际加载副本、Editor 保存件现值和传入 Player 前记录的 SHA-256，并核对 F0 TOI 与作者字段。PC-08 对照历史夹具字节和解码、重存、重开字段，直接从候选实际重存的二进制读取魔数，同时记录回执中的 schema 版本。
- PC-08 保留既有原生 2D 物理和关节回归门禁。共享 Rust 单测由 QA 批次调度。宿主非零、缺件、必需断言不符或候选输入在运行期间变化时，驱动返回非零，保留已启动进程的日志和汇总回执。

## 本次快速检查

- Python AST 解析、`--help`、`git diff --cached --check`、`python -B scripts/check-arch.py` 均退出 0。架构检查覆盖 25 个 crate，有 24 项既有软告警。当前工作树的 Git 候选输入检查退出 0。
- 使用已留存的 `fd2f1e9` Release 真实宿主回执、PNG、保存件和归档，经测试替身提供子进程结果，定向验证 11 类场景，测试脚本退出 0。正常场景驱动退出 0，PC-01～08 全通过，两档各 21 帧。PC-07 两件 SHA-256 均为 `da53f2819acc58b680ef0226f11edc0ebcb0603f9287ac64388d7b1c23356814`，PC-08 实物魔数为 `MSCENE40`、schema 为 40。
- 10 个故障注入场景中，驱动均退出 1，并保留 receipt 与已启动进程的日志。覆盖 Editor／Player 非零、主档保存件缺失、必需 PNG／作者检查点／运行态回执缺失、F105 法线偏差、PC-07 加载副本字节不同、PC-08 魔数不符及运行期间候选来源变动。主档 Editor 非零和保存件缺失均在启动 Player 前失败。
- 单独执行真实命令行候选预检，同一 Player 文件用作双端候选时退出 2，拒绝二进制身份不符，日志为 `candidate-reject.log`。

定向证据根目录为主工作区 `tmp/docs-artifacts/polygon-collider-2d/task_2d60bbd5/`。聚合回执 `directed-4843edc5/directed-receipt.json` SHA-256 为 `951eb6f49e638258f210d13abd6f68610368bc22bfdf02b83e4b607651870439`。同目录各子场景保留驱动回执及日志。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/polygon-collider-2d/task_2d60bbd5'
$retained = 'G:/work/github/MEgine/tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9'
python -B "$proof/directed-replay.py" (Get-Location).Path $retained $proof
```

## 待批次验证

`task_5c14ac13` 使用同一集成提交冻结的 Release 候选执行正式双端复验。定向回放的宿主子进程由测试替身提供，正式取证通过下列命令直接启动候选。

```powershell
crew-build -- python scripts/verify-polygon-collider-2d.py --editor $editor --player $player --candidate $candidate --output tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13
```
