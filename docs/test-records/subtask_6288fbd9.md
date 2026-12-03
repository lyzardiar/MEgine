# subtask_6288fbd9 等距 Release 验收

- 候选提交与三端 Build ID：7355b4abb6f7e4d48caa8962a43c1716474f33a6；Windows x86_64 MSVC Release。
- candidate.json SHA-256：91eabd02d2cf4da1d320cfef3a9b54b39e52e6b837016db3f707042f23577a6b。CLI：72732a7c232ff1a204a8b24b042b1d2573610734ba04948578fbb58e8aa79d01；Editor：6e7ba056f055eda8308a975e69839aebf45431701ba7b7a39d1b99956686ea7a；Player：844dc78d7ea8211e46a80703a499001deb60f089fd4738064b5587a4817a3d35。场景：51bc7207e0b3ae28d431a12926e4fa5057d810f8b04321ca1c7f8d48cf81e680。
- 指定目录直接运行 `crew-build -- python -B scripts/verify-isometric-candidate.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/7355b4a/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/7355b4a/me-player.exe --cli G:/work/github/MEgine/tmp/shared-release-candidates/7355b4a/me-cli.exe --evidence-root G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/tilemap-topologies/task_a866d6c9/7355b4a/isometric`：退出 1；`scripts/verify-isometric-candidate.py:117` 的 copytree 复制缺页项目图集缓存触发 WinError 3。映射盘也被 `Path.resolve()` 还原长路径，仍失败。请修复长路径支持。
- 为继续验收，用 `tmp/iso6288_runner.py` 加载未改动的候选脚本，只将 uuid4 的目录名固定为 iso6288，以 `--evidence-root G:/` 执行同样三端参数；退出 0。原始完整产物在 `G:/iso6288/`，轻量帧、日志和报告复制到 `G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/tilemap-topologies/task_a866d6c9/7355b4a/isometric/short-run-iso6288/`；报告 SHA-256 c34d5cc6ad915cd0ac3a9ddaaf26f3b9f94d4577aa9c54fa3c6126b261571994（去除空格）。
- A1：13/13，单位和非单位 TRS（含镜像）对账通过。B：单 patch，34 格／4 块，撤销 0 块，重做 34 格／4 块，擦空后和重开各 33 格／3 块，两次保存哈希相同；空操作和取消不增历史且不置脏。
- C1：default、saved、far、north、corner 五组，每组源图、Cook 图集、缺页回退分别与 Editor 全图 RGBA 比较，15/15 差异像素 0；含高立面 A/B、Sprite 穿插。corner 原帧 (152,90)=#00FFFFFF，(168,90)=#FF8800FF；far、north、corner 移位上传块数均 0。`editor/corner.png` SHA-256 4761bdb93ba365bf0ae786ed083cb1b7ced1132e2cb23a23cbb739a8f771a923。
- UI 回放报告 `short-run-iso6288/editor/isometric-report.json`：创建菜单、Inspector 通过；1600x900、1024x720、880x640 三种窗口均断言 Inspector 和 Palette 各 200 px 且焦点隔离。Scene 抓帧在 `editor/events/scene-1024x720/`。缺口：当前候选探针未输出正常／200 px 窄栏 Inspector 和 Palette 抓帧，故无法提供给 task_dd037697 作视觉走查；须补充离屏抓帧后复验，不能以 Game 或 Scene 帧替代。
- 验证范围：该候选 A1/B/C1、相关 UI 回放；未修改引擎代码。不存在人工桌面操作前提。

