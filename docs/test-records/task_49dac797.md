# task_49dac797：Canvas EventTrigger ET-06 复验

## 候选

- 源码 `c2d6a7e7d33ef89cd4bbb4396ed16108d55d9509`；`git merge-base --is-ancestor 253096bf2b3cf0f66813f6ca92668346e1f57450 HEAD` 退出 0。对二进制来源 `b92cd5bde59582c1f841d37da39958a226a47222` 同样退出 0。
- 共享清单 `G:/work/github/MEgine/tmp/shared-release-candidates/c2d6a7e/candidate.json`，SHA-256 `fc97340f8b11ab98ae5784fece65dbcfa9b4e4e1434db852583f75ba7991e4c7`。Release、Windows x64 MSVC、默认特性。来源提交与候选仅有 `docs/test-records/task_483c35d1.md` 差异；Cargo.toml 和 Cargo.lock 哈希与清单一致，复用候选，无需构建。
- Editor `G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/me-editor.exe`，117552128 字节，SHA-256 `dbc26b11b004fa14e3aacd0a7d53e28d215f9ddbc525f93aeb9dd8b3a77fa380`。供 `task_5b2ac90d` 复用。

## 命令与结果

在仓库根目录执行：

```powershell
& G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/me-editor.exe --nographics --verify-canvas-event-trigger-authoring G:/work/github/MEgine/tmp/docs-artifacts/task_49dac797/author --project assets/canvas-event-trigger --scene assets/scenes/ET-06-authoring.mscene.ron
python -B scripts/canvas-event-trigger/reconcile.py --author G:/work/github/MEgine/tmp/docs-artifacts/task_49dac797/author/inspector-authoring.json
```

两条命令退出码均为 0。独立核对输出 `fixture valid: 28 cases, 189 steps, 246 truth records` 和 `author report matches`。

- 640、200 px 的 Available 和 Missing 四种状态均通过：完整 `onPointerClick` 焦点提示与行按钮无重叠，排序及删除按钮命中通过。Method 标签宽度分别为 173、45 px。
- 缺失槽选择有效槽 #46 后，单笔事务恢复 Available，顺序 `[46,1]`；一次撤销恢复 Missing slot、`[3,1]`；一次重做恢复 Available、`[46,1]`。
- 原帧与操作回执在 `G:/work/github/MEgine/tmp/docs-artifacts/task_49dac797/author/`。四张 `inspector-{wide,200px}-{available,missing}.png` 为状态原帧；对应四张 `*-method-focused.png` 为 Tab 提示和行按钮同帧证据。`inspector-authoring.json` SHA-256 `a157017f0956c1b0dc25b8d5a6e76baf61d77d9d45ae472a46d1a311831dae1e`。
- 未受影响的运行和生产 Cook 沿用 `task_02ea7c1c` 原候选记录，本次未重跑；本次范围无待测项。字体加载警告来自系统字体 `mstmc.ttf`，未影响上述验收。
