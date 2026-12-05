# task_cd13a4e5 · RI-08 同源归档字段探针

`scripts/rigidbody-2d-archive-probe.rs` 复用原归档探针的旧档 RI-01 轨迹检查，通过候选的 `load_scene_ron`、`load_scene_bin` 及运行时入口读取归档。字段对账同时检查完整 `SceneAsset` 相等和 JSON 逐路径值。保存件以初始 RON 只将 stable ID 101 的刚体 `interpolation` 从 `None` 改为 `Interpolate` 后的值为期望。Cook 对账分别覆盖 RI08 和 Main。

## 来源与输入

- 解码器及运行时取自 `406a21d64afc9e0463349f92b4c859afe94a4c15`。Git 树 `02d8b9c633980ec6a5c9af054ea9a742476ee590`，`crates/me-scene` 子树 `17a828a2d7d44bad6b111f4d73bd7871d46257a5`。候选 `Cargo.lock` SHA-256 为 `6438a987dfca13b7aabe0214a3cb8574034ee5917209185e3fb4371d118d4f98`。
- 上游记录 `git show agentcrew/task_5aa36f53:docs/test-records/task_5aa36f53.md`，记录提交 `366568e65e2a64bafffdc7cdc0b3e666afeab128`。复用主工作区下的 `tmp/docs-artifacts/task_5aa36f53/rework/archive-rework/`。原 7c1ab50 探针在读取 schema 48 的保存 RON 时退出 101。归档目录内两份 Cook BIN 的头为 `MSCENE56`。

| 文件 | SHA-256 |
| --- | --- |
| `scripts/rigidbody-2d-archive-probe.rs` | `208d92f2bd2a0b6f43f960c065db2bde8af951eb99fbe48d07496b59297483be` |
| 候选 `crates/me-scene/src/format/fixtures/rigidbody_interpolation_v44.bin` | `16afbfa18c90d52caa33359fa4f10771d803515c8e54ede3fb5d64001a91e553` |
| 同目录 `rigidbody_interpolation_v44.ron` | `5297a50d3001847296a238b3f358761673dbb521019532055f9076826ed526d2` |
| `archive-rework/ri-08-initial.ron` | `fec3b62b1f57c7f785f8b9c5d45453c41a813da44a2197696436316d79c7e193` |
| `archive-rework/source/assets/scenes/RI08.mscene.ron` | `51de6dca46cbacc003862ab0852c67b09abdeb309a3016d0ea12e9250f319e6d` |
| `archive-rework/cooked/assets/scenes/RI08.mscene.bin` | `474d87208998eccef71561546d21c059dc89743931791014bdff48b661bffeff` |
| `archive-rework/source/assets/scenes/Main.mscene.ron` | `5618ef594cd941792a372eee21807608308b1e39e86308b97c7a50f0d28d4c2f` |
| `archive-rework/cooked/assets/scenes/Main.mscene.bin` | `7e0113c4729682b4878ac07f6c62566821b121a9b7bb2996f117eec62fe8957f` |

## 复现

在任务工作树运行以下 PowerShell 命令。主工作区 `G:/work/github/MEgine` 的共享 `target/` 由受管 Cargo 继承。

```powershell
$p = 'G:/work/github/MEgine/tmp/docs-artifacts/task_cd13a4e5'
$q = 'G:/work/github/MEgine/tmp/docs-artifacts/task_5aa36f53/rework/archive-rework'
New-Item -ItemType Directory -Force "$p/candidate" | Out-Null
git archive --format=tar --output="$p/candidate.tar" 406a21d Cargo.toml Cargo.lock crates plugins third_party assets/rigidbody-2d-interpolation
tar -xf "$p/candidate.tar" -C "$p/candidate"
New-Item -ItemType Directory -Force "$p/candidate/crates/me-scene/examples" | Out-Null
Copy-Item scripts/rigidbody-2d-archive-probe.rs "$p/candidate/crates/me-scene/examples/ri08_archive_probe.rs"
cargo build --locked --offline --message-format=short --manifest-path "$p/candidate/Cargo.toml" -p me-scene --example ri08_archive_probe
& "$env:CARGO_TARGET_DIR/debug/examples/ri08_archive_probe.exe" "$p/candidate/crates/me-scene/src/format/fixtures" $q "$p/report.json"
```

## 实测与范围

| 对账项 | 字段数 | 差异 |
| --- | ---: | ---: |
| 冻结 MSCENE44 与缺字段 RON | 81 | 0 |
| 初始 RON 应用预期插值变更后与 schema 48 保存 RON | 82 | 0 |
| RI08 保存 RON 与 406a21d Cook BIN | 82 | 0 |
| Main 源 RON 与 406a21d Cook BIN | 426 | 0 |

两份旧档均缺省为 `None`。32／64／128 Hz 分别采集每份输入的 3／5／7 帧，逐帧显示矩阵等于权威矩阵，且两份输入的轨迹均符合 RI-01 位姿。四组对账的完整解码对象均相等。相对于初始 RON，保存件只发生预期的 Actor 插值模式变更。

定向 Debug 构建和探针均退出 `0`。首次归档漏提取 `include_bytes!` 引用的夹具目录，构建退出 `101`，未运行探针。补齐同一提交的夹具后复跑通过。原始回执位于 `$p`，可供 task_5aa36f53 直接复用。

- `report.json` SHA-256 `0d45257484321987c36e34e3643a707156e3939c77a869333c144932d781eae9`。包含 671 条字段对账与 30 个旧档帧样本。
- `commands.json` SHA-256 `9b440e9cfc5aaf1a1ccc00dfe2f015e15805aa3e068664b21c1156534b55a852`。包含构建和运行的参数、退出码。首轮回执为 `commands-initial.json` 和 `build-initial.log`。
- `build.log` SHA-256 `24bacc9ab7e150142c879f652f212de30be136ea9ece4882bafa2052a590e4dd`，`run.log` SHA-256 `7eb0c345d5b1c72d3c8f21bb7b96e5ea2af33756ef147b47b0fa09ffb90a8de0`。
- 共享 `target/debug/examples/ri08_archive_probe.exe` 本次实测 SHA-256 为 `4fac256cd7bee63e35795ef8bd2705e88bb179330ca1a4c9743e63cfbcec3db4`。

验证范围为 406a21d 的归档解码和旧档无头轨迹。RI-08 Inspector 键盘与事务检查、Player 实际加载和跨包回归沿用 task_5aa36f53 的证据。
