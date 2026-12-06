# subtask_dfcc3be5 Player 双尺寸离屏验收

- 候选提交 `90102ca932116fde1f54df13e4c9c7da1034b9e0`，tree `b285297eab91069122fdbcfaf1a1f3254c6ec2ee` 与清单一致；Release Player SHA-256 `5d327764c93eef023d1a0c31cf5768104ad11f7cadd4665d5341f45f085010b8` 与清单一致。资产与该提交无差异。
- 暂存 `G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/player-run/project`，项目根保留 meproject.ron，资产位于 assets/canvas-virtual-list。原始日志同目录 `720p.log`、`768p.log`，SHA-256 分别为 `17ec20f366268c32421df160bc6e9ca68aa253bbf702cbde0ccb71932046e561`、`8de82439fc55f58cdbff3ab2fa1a68d38d69b0d3560901a701ba0be5b80bad4c`。
- 两档 F00～F05 检查点通过，F06 失败，进程退出 1。F06 预期删除 row_0001 后行数 2、高度 110、可见键 [row_0000,row_0002]、活动 2、池 1、取消 1 且原因 RowIdentityStale；实际行数 3、高度 170、原三键仍在、活动 3、池 0、取消 0、原因 null，点击数仍为 1。事件定义见 `assets/canvas-virtual-list/repros/events-720p.ron:10` 和对应 768p 文件。
- 复现（PowerShell，在项目根；将尺寸、tag 分别设为 1280/720/720p 与 1024/768/768p）：

```powershell
$run='G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/player-run'
$exe='G:/work/github/MEgine/tmp/shared-release-candidates/90102ca/me-player.exe'
& $exe --project "$run/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1280 --height 720 --canvas-event-script assets/canvas-virtual-list/repros/events-720p.ron --headless-capture "$run/final-720p.png"
& $exe --project "$run/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1024 --height 768 --canvas-event-script assets/canvas-virtual-list/repros/events-768p.ron --headless-capture "$run/final-768p.png"
python scripts/collect-canvas-virtual-list.py --candidate G:/work/github/MEgine/tmp/shared-release-candidates/90102ca/candidate.json --log "$run/720p.log" --out "$run/collected" --host player --resolution 1280x720
python scripts/collect-canvas-virtual-list.py --candidate G:/work/github/MEgine/tmp/shared-release-candidates/90102ca/candidate.json --log "$run/768p.log" --out "$run/collected" --host player --resolution 1024x768
```

- 两次采集器均退出 1：缺少完整 34 帧及 PASS 标记，未生成报告和探针。F07～F33 未到达；F19 三色与命中、三次过期取消零误触、F27 回调、F30/F33 点击须修复后重测，不可视为通过。未修改业务文件。
