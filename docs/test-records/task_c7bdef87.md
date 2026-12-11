# task_c7bdef87 Mixer AMX-11 添加分组按钮

## 变更

- `crates/me-editor/src/headless_audio_mixer_ui.rs` 按滚动内容高度构建 560／300／200 px 整栏视图，继续校验按钮边界、重叠、命中和正反键序。
- 另在 200 × 197 px Mixer 视口内验证 `Btn_MixerAddGroup` 初始裁切、反向 Tab 滚动、完整命中、Space 创建子组和一笔撤销。焦点状态使用生产渲染路径离屏取证。
- 焦点和窄栏依据 `docs/designs/audio-mixer-snapshots-ue.md` AMX-11、`docs/designs/audio-mixer-group-echo-ue.md` §4 和 `docs/designs/audio-mixer-compressor-ue.md` §4。

## 复现与验证

在仓库根目录执行。每次复跑使用新的输出目录。

```powershell
$out = 'tmp/docs-artifacts/task_c7bdef87'
New-Item -ItemType Directory -Force $out | Out-Null
& 'G:/work/github/MEgine/tmp/shared-release-candidates/dfa4efd/me-editor.exe' --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer "$out/baseline" *> "$out/baseline.log"
cargo run -q --locked --offline -p me-editor --bin me-editor -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer "$out/debug" --capture-audio-mixer-frames *> "$out/debug.log"
```

- 冻结候选 `dfa4efd` 退出 `1`。19 项通过，AMX-11 失败，原因为 `Btn_MixerAddGroup overflows the pane`。报告 `baseline/audio-mixer-editor.json` 的 SHA-256 为 `0cac4694fc88f3413a63fb20dae87a41561239b8478e2d0801fa70d774e65006`。
- Windows Debug 退出 `0`。20 项通过，0 项失败，含 AMX-11、ECHO-U01～06、CMP-U01～06、LP-07 和 RV-07。日志为 `debug.log`。报告 `debug/audio-mixer-editor.json` 的 SHA-256 为 `a60917e48d2d6c12b688365e2e9528c496e3e208eb4b2cca988bbb31498571ee`。
- 在原 200 px 宽的回放中，面板净高 1307 px，添加分组按钮底边位于相对纵坐标 1322 px。内容总高 1328 px，整栏回放按需增加 21 px。560／300／200 px 各通过 60／49／46 个按钮的边界、零重叠、命中和正反 Tab 校验。
- 短视口中反向 Tab 滚动 1125 px 后，按钮完整可见，文字和命中通过。Space 创建所选组的子组，一笔撤销恢复原配置。离屏整窗 `debug/amx-11-frames/mixer-200-add-group-focused.png` 为 1000 × 290 px，SHA-256 为 `ecca1684e660296afd5081383fda009a27c1d4ddba470afa643b4de86c8d5cc9`。
- `git diff --check` 退出 `0`。

## 待批次验证

- 在含本修复的共享 Release 候选复跑 AMX-11，并沿用批次覆盖 Echo／Compressor 的双端 PCM 和 Cook。当前变更范围为无头回放与证据采集。
