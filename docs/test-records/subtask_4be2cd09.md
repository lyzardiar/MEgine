# Canvas 坐标转换：Web Player 实际视口验收

- 任务：subtask_4be2cd09；验收范围：设计文档第 3、5 节中的实际输入、视口映射及两档局部坐标，不代表 CSC-01～15 全覆盖。
- 候选提交：`7a0182831766030e4e4ec7401eeee6afc4899eda`；Release、`x86_64-pc-windows-msvc`、default。候选 `G:/work/github/MEgine/tmp/shared-release-candidates/7a01828/candidate.json` SHA-256 `2206fae853c82addad9d7086923a2269e84ca304b280dabae2a9c447b379ec60`。实测 Player SHA-256 `9b4e1fa1d3125e233ff100ed48172d7c300786d94c9d3b35dba1623b44dff2d2`，与候选一致。Web 包复用父单产物；Web 启动报告 build_id 为 `web-wasm-release-a734d3c34ec53efa`，未独立证明该包由候选提交构建。
- 从本工作树执行（E=`G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38`）：`python G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/verify-web-viewport.py G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/web-viewport-bundle G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38`。退出码 0；Edge 158，`--headless=new`，BrowserWebGpu。

| 档位 | CSS 客户矩形 x,y,w,h | backing | DPR | DOM 指针事件 clientX,clientY | 回调预期 windowPos | 局部预期 |
| --- | --- | --- | --- | --- | --- | --- |
| A | 23,19,320,180 | 400,225 | 1.25 | down 58,51；move/up 84,63.5 | 76.25,55.625 | 41,-24.5 |
| B | 39,27,426,234 | 639,351 | 1.5 | down 74,59；move/up 115.5,77.25 | 114.75,75.375 | 56.5,-30.25 |

- 两档 DOM 几何与渲染报告一致，指针序列及无 GPU 错误断言通过。探针 `viewport-probe/assets/scripts/Button.js` 在 EndDrag 中同时断言 `ctx` 与 `ME` 局部坐标误差每轴不大于 0.0002，且两者矩形包含结果均为 true；通过时 A 显示绿色、B 显示黄色，否则红色。抓取像素分别为 `[0,255,0,255]`、`[255,255,0,255]`，因此这两组联合断言通过；JSON 不含各 API 的独立返回值，不能据此报告额外样本。
- 原生交叉复核：`native-viewport.run.json` 的 Player 和断言退出码均为 0；其声明的帧号、标签和视口与 `native-viewport.json` 实际帧逐项一致。A 第 4 帧 slot `[11,7,400,225]`、target `[400,225]`、DPI 1.25，输入 `[87.25,62.625]`、局部 `[41,-24.5]`；B 第 8 帧 slot `[36,24,639,351]`、target `[639,351]`、DPI 1.5，输入 `[150.75,99.375]`、局部 `[56.5,-30.25]`。此项为复核已有无头运行结果，未重跑 Player。
- 证据：`G:/work/github/MEgine/tmp/docs-artifacts/task_6fec6a38/web-viewport.json`，SHA-256 `fa0fd6ff9c3813a2fb1218e7960760ba6fc8fc501c4f04287ef26b7394521dec`；同目录 `native-viewport.run.json`、`native-viewport.json`。未发现本范围失败项；CSC 其他样本及 Web 包与候选源码的构建关联不在本次实测结论内。业务源码未修改。
