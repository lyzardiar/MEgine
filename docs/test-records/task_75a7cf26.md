# task_75a7cf26｜开放边缘碰撞体 Release 复验

结论：EC-07／EC-08 定向离屏回放通过；原帧与输入回执供 task_ac4fd380 继续视觉走查。本单未修改业务源码。原物理回执沿用 `docs/test-records/task_4e74c75e.md`，其候选不同，不能视作本次物理重测。

## 候选

复验前主干 `3bc2289694d9a676a1a6208f43db2b8a357e6ca5`，含 `3b4fc2f48f53a7e435f08de8a45f4bbc12e72e73`；构建工作树 `929a94d78c7582ce196b7d048ac5737f54a9b1fa` 与主干仅差本单记录。`994810d` 缺少本次修复，未复用。通过 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_75a7cf26/freeze-release.py` 使用共享 target 构建，实际命令 `cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`，退出 0；目标 x86_64-pc-windows-msvc、默认 features。冻结目录 `G:/work/github/MEgine/tmp/shared-release-candidates/3bc2289/`。

- `candidate.json` SHA-256 `fc677e58889577073ef417edc4ce2c0fc0a15209f7a92b906046646ee7994631`。
- `me-editor.exe` SHA-256 `8e3e325a31c59fe22a00f295c040271de54292c46e181c2c9bdbb14a497edabe`；`me-player.exe` SHA-256 `cef9a43e294df90156f0181d0fd41fb34c95b4f29bc782ab007d8d66f2d180af`。
- Cargo.lock SHA-256 `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`；Cargo.toml SHA-256 `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3`。
- 回放夹具 BLAKE3：edge `15185ec9dfcf4d973ce825100444f9793317cc9539b21b3ff96289f68443c3d8`；u-open `842834118e9ccd3a50c0aad52dd27b5cb7ed89d745cc887a11101f3ead7714b2`；其他夹具指纹见作者回执。

## 命令和结果

在本工作树运行以下命令两次，`<case>` 分别为 `EC-07`、`EC-08`，均退出 0：

```powershell
python scripts/verify-edge-collider-2d.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/3bc2289/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/3bc2289/me-player.exe --candidate G:/work/github/MEgine/tmp/shared-release-candidates/3bc2289/candidate.json --case <case> --output tmp/docs-artifacts/edge-collider-2d/task_75a7cf26/<case>
```

- EC-07 Editor 退出 0；320／200 px 各 49 步通过，32 帧。空闲布局、端点及中点标记、选中与拖动、插入删除及撤销重做、非法释放恢复轮廓与首错段 0、窄栏提示、退化及取消断言通过。U 形四点的三条线段和三个插入索引通过；末首开口悬停无命中，点击后点序、事务和脏标记不变。Player 不运行 EC-07 编辑器作者用例。
- EC-08 Editor、Player 均退出 0。Editor 320／200 px 的 Play／暂停只读及输入阻断各 9 步通过，6 帧；Stop 作者状态恢复、归档探针及双端运行回执通过。视觉回放断言覆盖三处修复：开放链专属手柄、非法回滚首错描边和 Play／暂停只读轮廓；原帧交由下游继续人工视觉审阅。
- 首次运行误将输出放在 `G:/work/github/MEgine/tmp/docs-artifacts/task_75a7cf26/`，宿主报 `output must be within tmp/docs-artifacts/edge-collider-2d`，退出 1、未运行用例；上方改正目录后的重跑通过。

## 证据

原始回执和原帧已复制至共享目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_75a7cf26/`：EC-07 `EC-07/run-e9c3ec9e/`、EC-08 `EC-08/run-cd946ceb/`。回执内记录的原路径为本单工作树；共享副本保持相同相对结构。EC-07 总回执 SHA-256 `8467bd93cd77893c2851b1c09b472cc261add0cfeb0796e917e77f5c0703ec91`，作者回执 `6f74ee5ba01bd08ab002c82a3d5a05e5251c06822235a20c8f2865c0a0ec1e00`；EC-08 总回执 `95bb239af47c482af4c45fd1adb8ea0f81a84ace55033e89b1311c3ebd34708b`，作者回执 `4a8b6f75c29f9ee3d194cac149311994f9a01e4e136111da7ab9544a58e5d73c`。失败回执与构建日志也保留在该共享目录。
