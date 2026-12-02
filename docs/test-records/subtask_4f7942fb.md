# subtask_4f7942fb · AspectRatioFitter 历史见证与归档回归

## 交付范围

- `assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.ron` 和 `Legacy40.mscene.bin` 是 AR-08 的历史数据对照，各配同名 `.meta`。场景保留带锚点、枢轴、偏移及旋转的作者矩形，带 ContentSizeFitter 的 ScrollRect 内容，以及指向同一 ScrollRect 的横纵 Scrollbar 与手柄引用。
- `crates/me-scene/tests/canvas_aspect_ratio_fitter_archive.rs` 验证旧 RON／MSCENE40 内存等值、缺省新字段和源字节不变，以及新 RON／MSCENE41、磁盘 Prefab 和实例字段覆盖。其余用例验证同场景及跨场景子树复制、AR-07 非法值保留与修复、失败事务只回滚实际引入的 RectTransform、Play 快照恢复作者模式／比例／矩形与 Undo 历史。
- 临时归档位于 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/archive-*`，测试退出时清理。运行布局、命中、像素和真实 Inspector 操作由下游分别验证。

## MSCENE40 生成方法

编码器来源为 `830ae826ccee999fde44fe06eb264fd485095e6a`。在该提交的托管工作目录放入旧 RON，将以下生成用例临时保存为 `crates/me-scene/tests/canvas_aspect_ratio_fitter_baseline_encode.rs`，执行 `cargo test -q -p me-scene --test canvas_aspect_ratio_fitter_baseline_encode`。

```rust
#[test]
fn encode_legacy_aspect_ratio_fitter_fixture() {
    let scenes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-aspect-ratio-fitter-history/scenes");
    let scene = me_scene::load_scene_ron(&scenes.join("Legacy40.mscene.ron")).unwrap();
    assert_eq!(scene.schema_version, 40);
    let output = scenes.join("Legacy40.mscene.bin");
    me_scene::save_scene_bin(&output, &scene).unwrap();
    assert_eq!(&std::fs::read(&output).unwrap()[..8], b"MSCENE40");
    assert_eq!(me_scene::load_scene_bin(&output).unwrap(), scene);
}
```

哈希核对命令为 `Get-FileHash assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.ron,assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.bin -Algorithm SHA256`。

- `Legacy40.mscene.ron` SHA-256 `a308b50caaf894f2aaf6e8a1b13b2262836567675c6aad56797f0a5008c244a2`。
- `Legacy40.mscene.bin` 共 44,504 字节，文件头 `MSCENE40`，SHA-256 `721c13358f13bb610f77b43413e88244053e879549f2e3cb5a2fe0a80e56eb3f`。

## 快速检查与待测

- 基线编码 `cargo test -q -p me-scene --test canvas_aspect_ratio_fitter_baseline_encode` 退出 0，1 通过、0 失败。原编码器写入并回读 MSCENE40，解码结果与旧 RON 逐字段相等。编码后已移除临时测试源。
- `rustfmt --check --edition 2024 --config max_width=160,use_small_heuristics=Max crates/me-scene/tests/canvas_aspect_ratio_fitter_archive.rs` 退出 0。独立静态核对也确认了 12 个实体、两个裁剪记录、两条 Scrollbar 及两份互异的 Scene sidecar GUID。
- `git diff --cached --check`、`git diff --cached --name-status -- docs` 和 `npm run check:asset-meta` 退出 0。
- 父分支合流后执行 `cargo test -q -p me-scene --test canvas_aspect_ratio_fitter_archive`。当前基线尚无新组件、MSCENE41 和相应的事务字段，七个定向用例留待合流统一执行。
