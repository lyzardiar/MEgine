# task_b6cf3fbd · Canvas 文本溢出统一验收

## 变更与范围

- `scripts/verify-canvas-text-overflow.py` 汇总同一冻结 Release 候选的 TO-01～08。覆盖 320×180、640×360 的 Editor Game／Player、TO-08 作者事务，以及 TO-01 的 FA／LK／IS 定向原生回归。
- 沿用历史档、IS 场景、FA 字体和原矩阵真值。测试字形禁用生成时间戳更新，便于对账夹具指纹。报告引用各探针直接写入的原始帧和回执，复跑使用新的输出编号。

## 复现

在仓库根目录使用 Python 3.11+，准备 Pillow 和 fonttools（本次使用 Pillow 11.1.0、fonttools 4.69.1）。以下命令使用已有候选，候选清单由二进制同目录自动读取。

```powershell
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/6794fa9'
crew-build -- python scripts/verify-canvas-text-overflow.py --editor "$candidate/me-editor.exe" --player "$candidate/me-player.exe" --output tmp/docs-artifacts/canvas-text-overflow
```

汇总文件为 `tmp/docs-artifacts/canvas-text-overflow/report-<编号>.json`。报告包含命令、退出码、失败复跑命令和原件路径。矩阵与常规回归原件位于 `tmp/docs-artifacts/cto/<编号>/`，IS 探针原件位于 `tmp/docs-artifacts/canvas-text-inline-sprites/<编号>/`。可向命令追加 `--case TO-02` 等参数定向复跑。

## 实际结果与待测

Python 语法解析、入口 `--help` 及 `git diff --check` 退出 0。待在提交后的干净工作树复跑冻结 6794fa9 的双端机器验收。

视觉走查沿用 task_43814a3e 的范围。FA／IS 打包、Cook 和 WebGPU 由各自专项验证覆盖。
