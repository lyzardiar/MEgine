# task_02ea7c1c · Canvas EventTrigger Release 验收

## 输入与范围

- 实测前核对远端集成基线 `refs/heads/rewrite/v2`、主工作区及当前隔离分支，三者均为 `70fbfe14c7843c6b40b164e9ad3d67abab5c8303`。远端 `refs/heads/main` 指向初始提交 `35136de2abb3e12b8db41807f030dd4621dd4684`，该提交没有本任务的实现和夹具。HTTPS 的 schannel 握手失败后，以 `git -c http.sslBackend=openssl ls-remote origin refs/heads/main refs/heads/rewrite/v2` 核对成功。
- 源码树 `5c70cd8448f8b4b749cad9c865448de5dfae6fdc`，`Cargo.lock` SHA-256 `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`，根 `Cargo.toml` SHA-256 `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3`。检查 `tmp/shared-release-candidates/` 后未发现同版三件套。此前的 `3bc2289` 配置相同，但源码树不同，且仅冻结 Editor／Player。
- 依据 `docs/designs/canvas-event-trigger-round3.md` §4～5，输入为 `assets/canvas-event-trigger/` 和 `scripts/canvas-event-trigger/`。固定映射 `cook-fixture-map.json` SHA-256 `8875cd3807473dbbb4801cb5012a8cdf95201cd45b6a07758bb0a2b20f7cf6a1`，独立真值 `expected-events.json` SHA-256 `0ff64f8bb411a365182acc2e4d26c5570eadd072390b469bb4eb4f2b15df6221`。
- 业务源码保持原样。运行原始证据位于主工作区 `tmp/docs-artifacts/task_02ea7c1c/`。目标为 Windows x64 MSVC，Release、默认特性、locked、offline，继承共享 `G:/work/github/MEgine/target`。

## 构建前检查

| 命令 | 退出码 | 实际结果 | 日志 SHA-256 |
| --- | ---: | --- | --- |
| `python -B scripts/canvas-event-trigger/audit_readiness.py` | 0 | 28/28 入口可映射，预期库存缺失 0 | `6aabab5bce3446def78d0d7ed7202c85bb4ae1af69ee77b380651263dbac8f5e` |
| `python -B scripts/canvas-event-trigger/validate_scenarios.py` | 0 | 28 子例、189 步、117 个有序符号事件 | `73049e00061b9390d401c6ead96682b72f32325ade0f27909b18610cb875486d` |
| `python -B scripts/canvas-event-trigger/reconcile.py` | 0 | 246 条独立预期通过库存与语义检查 | `5528129a8e39d6481f4a34bce653b72227830b549f83fc547e6fe49af8bfa725` |
| `python -B -m unittest discover -s scripts/canvas-event-trigger -p 'test*.py'` | 0 | 16 通过、0 失败，覆盖漏发、重复、交换顺序、错误槽和结果、取消后点击、诊断去重 | `248b695de282b8c598304fcc5d7c61aadd9fa5e1c7ecc6e2d10c371dffd9f631` |

以上为构建前检查和合成负例。实际运行另列。

## Release 候选与交接

- 实际命令 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/freeze-release.py`。队列中执行 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，退出 0。日志 `release-build.log` SHA-256 `ae3b84f6e423fad4130ea745034191caad7d377508c63629dc52d90e461acd4b`。
- 主工作区 `tmp/shared-release-candidates/70fbfe1/candidate.json` SHA-256 `2d9c047005b110059b4db0d28bb773682a3ca1eff8c97a3f2080a5be9a8ec02d`。同目录三件实物已重新计算 SHA-256。

| 实物 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `me-editor.exe` | 116761600 | `f6f18ffa452e3f2527aee7dfc9ac58ab90a0ddc90a852b6f46c035e4f8fad3c9` |
| `me-player.exe` | 71593472 | `60b025c26e3b4e67cc0d82017d3c18f0f621671f462d9c4bdf424197c513593b` |
| `me-cli.exe` | 52819968 | `75bdc4d5a4ccd6feaa4da7bb15a7e86b06ddb5ebfec1eda909961615be1d34ec` |

## Editor 专属会话与作者结果

- `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/verify-candidate.py replay ET-07-pause ET-07-freeze ET-07-editor-session` 退出 0。各子例生成输入、Editor 运行及独立对账均退出 0，有序记录分别匹配 7、7、8 条。暂停／冻结取消捕获，恢复后焦点仍为 A。两次 Play 首帧焦点均为 C，Stop 确认恢复场景、选择、dirty 标记及历史，第二次 Play 无残留捕获。原始命令和三类报告在 `cases/<case>/`。
- `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/verify-candidate.py author` 退出 0，离屏 Editor 和 `reconcile.py --author` 均退出 0。编辑回调 0，移动撤销为 `1,3`，移动重做、删除撤销和保存重开为 `3,1`。Play 只读，同名脚本重挂得到槽 46，原槽 3 依然为 `Missing slot`。
- `author/inspector-authoring.json` SHA-256 `9396dbfed73deb943803a16edcf7d673e582ffa1e49a7d3b3dd31e6fe4d1aef7`。同目录保留 `inspector-{wide,200px}-{available,missing}.png` 四张离屏原帧，实测内容宽 640／200 px，供 `task_5b2ac90d` 走查。

## 定向 Rust 回归

通过 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/run-regressions.py` 执行。共同命令前缀为 `cargo test --locked --offline -q --message-format=short`，`RUST_MIN_STACK=16777216`。逐条命令及退出码见 `rust-tests.jsonl`。

| 追加参数 | 退出码 | 实际结果 | 日志 SHA-256 |
| --- | ---: | --- | --- |
| `-p me-scene --test canvas_event_trigger_archive` | 0 | 3 通过，归档、写回和历史无 Trigger | `3ee1aa241007fff43b1fbf5f73582ed466b6fce22dfcc852d19303a7b744c375` |
| `-p me-ui-bridge --test canvas_event_trigger` | 0 | 1 通过，遮罩、路由及宿主边界 | `215e55b3f477253f6f6bac691e9eb51472369c3705e54379bb9fd3bd100a47e4` |
| `-p me-ui-bridge --test canvas_scrollbar_runtime sb02_legacy_viewport_wheel_and_drag_keep_the_same_offsets_without_scrollbar_changes` | 0 | 1 通过，既有 ScrollRect 滚轮及拖动偏移 | `c45e4927053e3eca6053b108bd685fb03a4a1240903d3c21cef37842eb0cc5dc` |
| `-p me-ui-bridge --lib same_physical_confirm_release_recovers_and_suppresses_pointer_duplicates` | 101 | 1 失败，`crates/me-ui-bridge/src/canvas_focus_tests.rs:108` 的 `!right.consumed && right.click.is_none()` 断言失败 | `544948523de6d52f85afa5bf237bfdbe20bd93c6be9dd66a1a4e61bdd1c1c8b5` |
| `-p me-script --lib canvas_trigger_et05_exact_slot_order_and_receipts` | 0 | 1 通过，脚本槽次序和结果 | `e32081031d4eded5f0ff0d92c79fee68371e7bdb48b884a0bb9316eaba289d53` |

按钮失败现有断言同时检查右键消费及点击；该日志只能确认组合断言失败。请程序复核既有右键透传与键盘确认交互，修复后重跑该用例及 ET-04。

## 生产 Cook

- `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/verify-candidate.py prepare` 最终退出 0。每包实际执行冻结的 `me-cli.exe build <project> --target windows --out <cooked>`，完整参数、逐包退出码与日志 SHA-256 见 `prepare.jsonl`。主夹具产出 12 个场景归档，作者保存、缺失副本、旧 RON 和旧 BIN 各产出 1 个。五包内的 Player 均与冻结 SHA-256 一致。
- `cooked-artifacts.json` SHA-256 `3a1ca0989db2d21614c4baaadcbb5377cbfa439d9d4330c462c94cd30ed1cc00`。旧 BIN 打包前后均为 `6504f975611367c44a13e7f44e53f8d688048c9cd98d323b220bc23b487028ca`，旧 RON 的 Cook 输出为 `6e8ab757fa86a4ea4ed1043c817b7dc26e466a59b8bb42f1c135b10744206972`。五包的 `build-manifest.ron` 位于 `cooked/<包名>/`。
- 首次准备脚本因作者清单省略可选 `scenes` 字段，对临时副本施加的文本断言退出 1，尚未调用 Cook。调整临时脚本接受字段缺省后，保留同一作者输入和同一冻结候选重试。

## ET-04 双端实测

`python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c/verify-candidate.py replay ET-04` 最终退出 0。Editor、Player、逐端独立真值及共享顺序对账均退出 0，各匹配 25 条记录。C 的内建动作 3 次，Trigger Click 2 次。两端事件 SHA-256 均为 `404a5c2f992ca39f20973db3778e3b2a374062d77e2524cdf81c463d8cef38fd`，路由 SHA-256 均为 `1317446644e8d493c518f9e45bd5a6e44f228994cc5a29cde5c6aff004f17b0e`。

Player 初次命令遗漏固定 `--width 320 --height 180`，参数校验退出 1，保留 `cases/ET-04/player-initial.log`。修正参数后完成离屏回放。ET-04 验证左键和导航的规定顺序；右键组合断言仍列为定向回归失败。

## 集成版本补验（2658920）

验收时远端 `rewrite/v2` 为 `310bbe6baebb56271d7e7f18c904d69c84fc1823`，本工作树 HEAD 为 `72ac4ded63f8a74b3d02cd5dc48eaae2037d15f4`。`git diff --name-only 2658920 HEAD -- crates Cargo.toml Cargo.lock assets/canvas-event-trigger scripts/canvas-event-trigger` 与同命令对 `310bbe6` 均无输出；复用同源 Windows MSVC Release、default、locked/offline 三件套，未重复构建。候选 `G:/work/github/MEgine/tmp/shared-release-candidates/2658920/candidate.json` 当前 SHA-256 `8f0b8dc53d289bfe345cef3feb7feb9951009c090490e2dd87789d356d69973f`，与上游摘要的清单指纹不同，实际三件二进制 SHA-256 均与现有清单一致：Editor `891332d0d8954e44a636290154206fc858d2b41c9e24749063d6f7f0117baec7`；Player `9d3ed3da3c21096de9ff1d7a7f262d52e8f9908f00a72ed80f37f198e012c206`；CLI `36833a3723653b131fc9a1b41ecd16d8d52627dbbe717b7e0bb7e6a1a80b5a70`。清单变动原因未确认。

证据目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c-2658920/`。`crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c-2658920/verify-candidate.py prepare` 退出 0，作者操作和独立对账及 base、saved、missing、legacy-ron、legacy-binary 五包生产 Cook 均退出 0；Cook 调用和指纹见 `prepare.jsonl`、`cooked-artifacts.json`（SHA-256 `c6a02d9073392813b813213bcdaafd8ab62d0c82fd618179fc116d9d3ba5d966`）。作者报告 SHA-256 `39c3d52cb60a086b3210d8fa53185aa5fdc99ac75d69d64416ac083e5793d529`，宽栏和 200 px 产物留作者走查。

`python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c-2658920/verify-candidate.py replay ET-01 ET-02 ET-03 ET-04 ET-05 ET-06 ET-07 ET-08` 退出 0。27 个运行子例均通过适用端独立真值，适用双端共享顺序均通过；第 28 个是上述作者子例。各项命令、报告及指纹位于 `cases/<case>/commands.jsonl` 和 `result.json`。ET-04 结果报告 SHA-256 `221da1361f8852c437ca1e6f82788e58fa98da1bb83ab8cf8195bf7caef32d81`；Editor 专属 ET-07 会话报告 SHA-256 `7b2fd6a42f8e7d95b858536ece8adfdaa156a748a2789862960ba41e7e72828f`。

当前源码再次执行 `$env:RUST_MIN_STACK='16777216'; cargo test --locked --offline -q --message-format=short -p me-ui-bridge --lib same_physical_confirm_release_recovers_and_suppresses_pointer_duplicates`，命令进程退出 1，1 失败、0 通过，仍为 `crates/me-ui-bridge/src/canvas_focus_tests.rs:108` 的 `!right.consumed && right.click.is_none()` 组合断言。仅凭断言无法区分哪一半不成立。需程序修复或澄清预期后复跑本测试和 ET-04。其余遮罩、ScrollRect、脚本槽及归档定向测试沿用上面 70fbfe1 的实测，非 2658920 重跑结果。业务源码未修改；待修复此按钮门禁并重验。


## 右键修复后复验（40a856f）

- `origin/rewrite/v2` 为 `e33ecd4f95af7d3c84278c37d89a5126f8eeac56`，冻结工作树 `40a856f96680e3ce5169c595c89e198cbebeb626` 与其在 `crates`、`Cargo.toml`、`Cargo.lock` 下无差异，且包含修复 `fe90a735cf328ca63fb70a1c07036c5d410edc51`。未找到含修复且源码一致的共享候选。
- `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c-e33ecd4/freeze-release.py` 退出 0，使用共享 target 增量构建 Windows MSVC Release、default、locked/offline 三件套。清单 `G:/work/github/MEgine/tmp/shared-release-candidates/40a856f/candidate.json` SHA-256 `09f830826bef2858faa42e399ec83c27ba889e421f35b1233077e2263b231898`；Editor `2004a0868368d52e01b6352921fa3b5f69a4ca80b9e403399b822217c8b5d3cf`，Player `be23b4413caf9441e6b3e018e917800740b1bccb0707e3dfbfb40a52cd65413e`，CLI `f0052aeab79a4ab2b55c5aa58ab743a2e3503e45d67027b493c9831e73d80179`。构建日志 SHA-256 `43f84e3bae6d0f6821dff3fe80ee46687efe2bb77fe037fcb1d074615213c02c`。
- `$env:RUST_MIN_STACK='16777216'; cargo test --locked --offline -q --message-format=short -p me-ui-bridge --lib same_physical_confirm_release_recovers_and_suppresses_pointer_duplicates` 退出 0，1 通过、0 失败；原右键组合断言修复通过。
- `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c-e33ecd4/verify-candidate.py prepare` 退出 0；作者操作及独立真值均 0，base、saved、missing、legacy-ron、legacy-binary 五包生产 Cook 均 0，Cook 指纹清单 SHA-256 `0940f112c659559ddf98257608020e1ae5f8c23beccd8d3374a9072165fa9990`。
- `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_02ea7c1c-e33ecd4/verify-candidate.py replay ET-04` 退出 0；Editor、Player、两端独立真值和共享步内顺序均 0。结果 `cases/ET-04/result.json` SHA-256 `221da1361f8852c437ca1e6f82788e58fa98da1bb83ab8cf8195bf7caef32d81`，双端事件各 `404a5c2f992ca39f20973db3778e3b2a374062d77e2524cdf81c463d8cef38fd`，路由各 `1317446644e8d493c518f9e45bd5a6e44f228994cc5a29cde5c6aff004f17b0e`。
- 此次仅重验 ET-04 和受修复影响的按钮门禁，其余 27 个运行子例、作者子例、遮罩、ScrollRect、脚本槽及宿主证据分别沿用上文所记候选的实测，不冒称在新候选重跑。可放行 task_5b2ac90d 使用上述同一 Editor 执行独立作者走查。业务源码无变更。
