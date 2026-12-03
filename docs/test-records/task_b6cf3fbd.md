# task_b6cf3fbd · Canvas 文本溢出统一验收

## 变更与范围

- `scripts/verify-canvas-text-overflow.py` 汇总同一冻结 Release 候选的 TO-01～08。覆盖 320×180、640×360 的 Editor Game／Player、TO-08 作者事务，以及 TO-01 的 FA／LK／IS 定向原生回归。
- 沿用历史档、IS 场景、FA 字体和原矩阵真值。测试字形禁用生成时间戳更新，便于对账夹具指纹。报告引用各探针直接写入的原始帧和回执，复跑使用新的输出编号。
- 原始探针使用短目录，汇总文件支持 Windows 扩展长度路径。报告记录本次的 `--case` 选择、失败首差与单项复跑命令。

## 复现

在仓库根目录使用 Python 3.11+，准备 Pillow 和 fonttools（本次使用 Pillow 11.1.0、fonttools 4.69.1）。以下命令使用已有候选，候选清单由二进制同目录自动读取。

```powershell
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/6794fa9'
crew-build -- python scripts/verify-canvas-text-overflow.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --output tmp/docs-artifacts/canvas-text-overflow
```

汇总文件为 `tmp/docs-artifacts/canvas-text-overflow/report-<编号>.json`。报告包含命令、退出码、失败复跑命令和原件路径。矩阵与常规回归原件位于 `tmp/docs-artifacts/cto/<编号>/`，IS 探针原件位于 `tmp/docs-artifacts/canvas-text-inline-sprites/<编号>/`。可向命令追加 `--case TO-02` 等参数定向复跑。

## 实际结果

在干净工作树使用脚本提交 `4dc3b5dd18e628b915f734308054be2468d87f00`，按上方规格命令复用冻结候选 `6794fa9ecbbfdd9039898113f76ea7bd143555fb`，退出 **0**。TO-01～08 的通过回执数依次为 26、6、18、18、6、24、6、7，共 111 条。64 次矩阵进程全部退出 0，覆盖双端双尺寸各 16 次。36 组对账全部通过，可用整帧的最大通道差为 0。TO-01 的 24 组旧 RON／MSCENE41 对 Legacy 比较均为像素零差。TO-02 的固定点 `(102,114)` 双端均为纯白，全体固定探针最大差为 0 LSB。TO-08 作者探针及 FA／LK／IS 原生回归均退出 0。

- 汇总 `tmp/docs-artifacts/canvas-text-overflow/report-7d9d2bd39b.json`，SHA-256 `70bdca596e21a9f363d4bd3a24aead8859230677a1a9ced8c478fce39315d0ce`。
- 原始证据 `tmp/docs-artifacts/cto/7d9d2bd39b/` 与 `tmp/docs-artifacts/canvas-text-inline-sprites/7d9d2bd39b/`。复核了冻结清单、双端二进制、57 个受版本管理的输入文件、生成字体及矩阵报告和抓帧指纹。
- Python 语法解析、入口 `--help`、定向复跑命令拼接检查与 `git diff --check` 退出 0。

在同一个 357 字符的 Windows 报告路径下验证通过和失败写盘。正常 TO-02 退出 **0**，生成 `report-4932e99794.json`，SHA-256 `93a342f35f0c4eec0f4e27b608480592b23d7c6fe65272e4b0f9e9d618e18eda`。负向探针在进程内把 `(51,57)` 的预期颜色改为背景色，四次原生运行均退出 0，统一入口按断言退出 **1**，首差 235 LSB，生成 `report-8e8c993e26.json`，SHA-256 `4f8cf5f747c4f09de656ac42db4c14cea8653185407ca6a61db359d332707845`。两份报告都保留 `--case TO-02`，负向报告另有该项的失败复跑命令。

```powershell
$deep = 'tmp/docs-artifacts/canvas-text-overflow/' + ('long-path-a' * 9) + '/' + ('long-path-b' * 9)
python -B scripts/verify-canvas-text-overflow.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --output $deep --case TO-02
python -B tmp/docs-artifacts/canvas-text-overflow/check-failed-probe.py scripts/verify-canvas-text-overflow.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --output $deep --case TO-02
```

## 下游验证

视觉走查沿用 task_43814a3e 的范围。FA／IS 打包、Cook 和 WebGPU 由各自专项验证覆盖。
