# task_5aa36f53：RigidBody2D Release 验收

结论：部分通过，不能完整签收。指定候选是 406a21d64afc9e0463349f92b4c859afe94a4c15；当前 origin/rewrite/v2 为 c85ba264d8d3ca360a6eb38182b25df5a13e24cd，两者构建输入有差异，本结果仅适用于指定候选。未修改业务源码。

## 候选与指纹

`G:/work/github/MEgine/tmp/shared-release-candidates/406a21d/candidate.json` SHA-256 `670099916b5e2948af6cb923b1e28a3b955bc6fab44f1b50365a75707b77b140`。Windows x86_64 MSVC Release，清单构建退出 0。实际核对三端与清单一致：Editor `42cd8d0f719704e064e707a13acf746bc51cb79083455c00535da0179c7abc89`；Player `654da666e63908af60357ea0ab9310eb6ff9bbf8a74cf1a5903f02267720d36f`；CLI `0af200814c66d96ed59afe1fefa3474afccf9121d64ff3a6cd1e04e32ac27b03`。

## 实测

以下 `$c` 为上述候选目录；`$p` 为 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_5aa36f53`；`$old` 为 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-f54cc054`。原始结果及日志保留当地 tmp，不纳入版本。

- RI-06：`$c/me-editor.exe --nographics --project $p/source --verify-rigidbody-2d-interpolation $p/editor` 退出 0；`python -B G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/audit-ri06.py $p/editor` 退出 0，12 对 24 张 Scene/Game 同帧图、26 轨迹、每象限最少 10 线框像素。帧报告 SHA-256 `a40191fb730c65c2ef210422212f2130b6b63ae9d7f5f8a8a9b6006ffb845564`，轨迹 `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4`。图和帧标识在 `$p/editor/ri-06-frames.json` 及其同目录 PNG。可将上述同一 Editor 和图交 task_2f63ff5f 作视觉复核，但不代表整批签收。
- 双端轨迹：`$c/me-player.exe --nographics --project $old/cooked --rigidbody-2d-interpolation-report $p/player-old-cook` 退出 0；比较脚本对明确复制的本轮 Editor 与 Player 输出 `$p/compare-verified` 退出 0：26 会话、124 帧、98 步、68 事件；Player trace SHA-256 `6595cc014be62686d7b96298e4926cb6a7c49779aa78af2c44ae8ae6b40d5135`。Cook 为旧候选生成，不能称为本轮同源 Cook。
- Editor 物理：`$c/me-editor.exe --nographics --verify-physics-2d $p/physics-editor` 退出 0。Player 物理：`$c/me-player.exe --nographics --project $old/physics-cooked-retry --physics-2d-mvp-report $p/physics-player.json` 退出 0，报告 passed=true、4 次回放，SHA-256 `4f9487ab966af82b20005d8243da6ab55e5a22309cea91aa97239d6a9741cbe5`；日志有 SceneMetaMissing 提示，实际使用旧 Cook 包，尚缺新 CLI 同源 Cook 复验。
- 相机：`python -B scripts/verify-camera-follow-2d.py --candidate . --editor $c/me-editor.exe --player $c/me-player.exe --run-id task_5aa36f53-direct` 退出 0，35 检查、0 失败；报告 `tmp/docs-artifacts/testing-batches/camera-follow-2d/task_5aa36f53-direct/summary.json`。
- Play 复合回退：`$c/me-editor.exe --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/task_5aa36f53-retry-01 --composite-collider-play-scene-only` 退出 0，6 项通过；像素与帧报告 `tmp/docs-artifacts/composite-collider-2d/task_5aa36f53-retry-01/editor-play-fallback-receipt.json`，SHA-256 `66bb706ae704192cfad3fb974306248ad3b64d5d5f8485bdd7947a4e177b891b`。首次目录已存在导致退出 1，日志 `$p/composite.log`，另用新目录重试通过。
- RI-08：本轮 Editor 作者态 10 检查点通过；旧档与保存件全字段相等仅有上游 7c1ab50 独立探针的历史证据，未在 406a21d 同源 Cook 上重新验证。

## 缺口及复现

`crew-build -- $c/me-cli.exe build $p/source --target windows --out $p/cooked` 在受管队列等待超过四分钟未开始，停止排队退出 1，日志 `$p/cook.log`；并非编译或 Cook 的实际失败。需队列可用后重新 Cook RI 与物理夹具，重跑 Player 状态、RI-08 旧档及保存件完整字段断言。Play 独立碰撞体的定向像素断言未完成；RI-06 的普通 Scene 图和复合回退报告不能替代。不能判 RI-01～08 全部通过。给视觉签收任务的交接信息为上述 Editor 指纹、RI-06 报告与 PNG 路径；本单没有直接向其他任务发送消息的授权或通道。
