# Hub 置顶｜71bcbdde 候选安装预检

候选安装预检通过。将四件 Release 程序和匹配的安装描述交给 `task_9457622a` 执行 HPIN-07。

## 来源与构建

- 固定源码 `71bcbdde3b31c468c9f19034010b547403ce791a`，树 `6af6f099c8be2cd1c607d696edd1a5a544e54970`。置顶合入 `5785a9f0962fb82ee12061153a54afe70e680e91` 是其祖先，`git merge-base --is-ancestor 5785a9f 71bcbdde` 退出 `0`。
- 远端 `rewrite/v2` 核对值为 `42a4a38e04c400cc1fbc1299db38ca9d0401090c`。本单验收按制作人指定的固定候选执行，以保持四件程序同源。
- 从固定提交运行 `git archive --format=tar --output=<source.tar> 71bcbdde3b31c468c9f19034010b547403ce791a`，解包至主工作区 `tmp/docs-artifacts/task_68c6e3e4/source/`。导出 `Cargo.lock` 的 SHA-256 为 `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`，Git blob 与固定提交一致。
- 在该导出目录用 PATH 中的受管 Cargo 运行 `cargo build --release --locked -p me-hub --message-format=short`，退出 `0`。目标 `x86_64-pc-windows-msvc`，默认 features，Rust `1.100.1`，继承主工作区共享 `target/`。Cargo 报告耗时 1 分 15 秒。原 Editor、Player、CLI 从 `tmp/shared-release-candidates/71bcbdde/task_a7a77bce/` 复用。

## 冻结文件

安装根为 `G:/work/github/MEgine/tmp/shared-release-candidates/71bcbdde/task_68c6e3e4/`。Editor、Player、CLI 以硬链接保留在安装根内，扩展清单记录三件程序各自的原路径。

| 文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `me-hub.exe` | 15,517,184 | `a5d644a7daaa82be9b54951742846c630c30d119450c36512f4397a5c8634c10` |
| `me-editor.exe` | 117,508,096 | `dfc0896e78b5dc45bd445567d28e9b55efecdd96556267c35a3030f61fa471ff` |
| `me-player.exe` | 71,944,192 | `3684308dbc53711a1ae1e58a42fcc4387ac1e7fbece2a0ee7de554a31cc4e1b1` |
| `me-cli.exe` | 52,913,664 | `03ce10e63f26f8d17b8e37ab3c2f3874fdb744f2a3e1fdc5afe3df42c4566ef6` |
| `me-engine.ron` | 268 | `8872b01000ceb19eee6c7f956dcd70c148a23871d41e6746cdf640c8cb481853` |

扩展 `candidate.json` 的 SHA-256 为 `6ec79055cbd343c1afed5696b2c47d5dbba4ce23070b9b85598947b30a877ead`。构建前共享 `target/release/me-hub.exe` 的 SHA-256 为 `7c1e1bac005f206a1b6581cd2c052c20c1b6af80b5d1b8c59f6ad74cf9754c23`，与新 Hub 不同。旧 Hub 的源码归属未知，比较仅覆盖文件指纹。

## 无头校验与交接

| 命令或检查 | 结果 |
| --- | --- |
| 对原 Editor、Player、CLI 执行 `Get-FileHash` 并检查长度 | 三件均匹配原冻结清单 |
| `me-hub.exe --state-dir <隔离目录> engine describe` | 退出 `0`，生成安装描述。Schema 1，版本 `2.0.0-alpha.0`，构建 ID `dev-2.0.0-alpha.0-x86_64-pc-windows-msvc` |
| 安装根内 Editor、Player、CLI 各运行 `--engine-info` | 三件均退出 `0`，各自角色正确，版本、构建 ID 和平台均匹配安装描述 |
| `me-hub.exe --state-dir <隔离目录> engine add <安装根>` | 最终安装根注册退出 `0`。Hub 验证了安装根内的 `me-editor.exe`、`me-player.exe`、`me-cli.exe`，回读描述与落盘一致 |
| 复算最终安装根各文件的 SHA-256 | 五件均与扩展清单一致 |

原始证据位于主工作区 `tmp/docs-artifacts/task_68c6e3e4/`，包括 `hub-build.log`、`hub-build.exit`、`old-hub.json`、各角色 `*-engine-info.ron` 和 `final-engine-add.ron`。

HPIN-07 的两个工程启动、`Ready` 核对和缺场景失败路径由 `task_9457622a` 使用此安装根执行。本单完成候选准备及安装预检。
