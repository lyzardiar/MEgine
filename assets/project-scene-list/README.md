# 项目场景清单验收夹具

Outpost 和 Sanctum 共用金色路标，各有一张专属 16×16 徽章。DraftSandbox 在原始清单禁用。损坏样本由驱动复制到隔离工程。组件脚本位于挂载资产目录，入口脚本由 `meproject.ron` 引用。

在包含场景清单实现的干净候选树根目录，使用同一次 Windows 编译生成的三个可执行文件：

```powershell
python scripts/verify-project-scene-list.py --candidate HEAD --bin-dir target/release --out tmp/docs-artifacts/testing-batches/project-scene-list/candidate-01
```

脚本依赖 Pillow。每次传入新的输出子目录。然后可复用双端 LaunchReport、Canvas 事件脚本、离屏 PNG 和日志进行走查。结论见 `receipt.txt`，完整命令、退出码、二进制 SHA-256 及分项结果见 `receipt.json`。失败前的生命周期断言只读取检查点之前的日志，以便区分主动切场与进程退出时的销毁。

单独复跑 Editor 可使用：

```powershell
target/release/me-editor --nographics --verify-project-scene-list tmp/docs-artifacts/testing-batches/project-scene-list/editor-01
```

`--scene-list-fixture-only` 将 Editor 检查限于场景和侧车解码、Outpost 首帧以及一次真实 Canvas 点击。完整验证器比较可见 Sprite 缓存绑定、共享 GPU 槽位和往返实体数。如需在驱动层核对已释放 GPU 对象和共享槽位的上传代数，需与渲染器驻留统计对照。
