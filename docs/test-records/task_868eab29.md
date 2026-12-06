# task_868eab29：传送带夹具与比较器

- 变更：`assets/physics-2d-surface-effector/meproject.ron`、`assets/physics-2d-surface-effector/assets/scenes/Main.mscene.ron` 及其 `.meta`；`scripts/verify-surface-effector-2d.py`。
- 范围：SFE-01～07 共 26 个固定轨迹变体；两端独立位移、速度、事件和逐步对账。唤醒反向测试暂以第 61、121 步切换、90～120 与 150～180 窗口为接口约定，规格未指定切换步号，须与运行器一致。
- 命令：`python tmp/docs-artifacts/task_868eab29/selftest.py`；退出码 0。合成正常轨迹通过 26 个变体；错号、漏事件、错步各退出 1，分别定位 `SFE-02/positive step 120`、`SFE-01/stationary step 0`（缺少第 1～60 步的进入事件）、`SFE-01/stationary step 31`。合成脚本与 JSON 在 `tmp/docs-artifacts/task_868eab29/`，并非引擎观测。
- 待测：表面效应器组件、双端无头运行器和 Cook 尚未合入当前分支，无法进行真实加载和运行对账；SFE-08～10、查询掩码、暂停及视觉证据由相应用例执行方覆盖。场景组件字段依据规格编写，需集成后验证归档 schema。
- 规格问题：§4.2 SFE-04 要求 `p[135]-p[121]=0.300000`，但固定步长度 1/60 且 `vx=1.2` 时该间隔只有 14 步，匀速位移为 0.28；脚本按文字要求检查 0.30（容差 0.01），真实正确轨迹可能因此失败。需上游明确起点为步 120 的抬升后位置，或修正真值与观测协议。
- 资产 sidecar 检查：暂存后执行 `npm run check:asset-meta`，退出码 0，missing/untracked/errors 均为 0。
