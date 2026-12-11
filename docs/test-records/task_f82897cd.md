# task_f82897cd · Canvas 多点触控规格验证

## 变更路径

- [docs/designs/canvas-multi-touch.md](../designs/canvas-multi-touch.md) 定义独立触点路由、鼠标兼容、焦点、坐标和 CMT-01～CMT-10 回放契约。
- `docs/test-records/task_f82897cd.md` 记录本轮验证结果和运行待测项。

## 本轮检查

| 范围 | 命令或操作 | 结果 |
| --- | --- | --- |
| 夹具提取 | 执行规格 §5.2 的 PowerShell 提取命令 | 版本 1，提取 10 个用例，退出码 0。 |
| 回放静态核对 | `python tmp/docs-artifacts/canvas-multi-touch/check-fixture.py tmp/docs-artifacts/canvas-multi-touch/fixture.json` | 10/10 用例通过静态检查。核对用例编号、78 条输入、76 行路由真值、34 条状态断言的边界，复算命中、局部坐标和 Slider 取值样本，检查文档相对引用。退出码 0。 |
| 提交范围 | `git diff --cached --check` 和 `git diff --cached --name-status -- docs` | 暂存差异和文档范围检查，退出码 0。 |

提取文件 `tmp/docs-artifacts/canvas-multi-touch/fixture.json` 的 SHA-256 为 `3A2B03268413C2800CE36DA94FE58338D2FCFF4AC1EE55029C042E23A11FFADF`。本地核对脚本和提取夹具均在该目录。

## 待批次验证

本轮为规格交付。共享测试和各宿主的 CMT 运行回放待实现后执行，命令见规格 §5.2。重点核对原生宿主取消和 Web 捕获丢失的接线、软键盘请求及触摸合成鼠标过滤。静态结果仅覆盖夹具与预期一致性。
