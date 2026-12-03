# subtask_d68cf295 Canvas Image 源滤波与 Alpha 快照

依赖阈值归档提交 `de8b453`。实现依据 `docs/designs/canvas-image-alpha-hit.md` §2.2 和 AH-02。

## 变更路径

- `crates/me-render/src/sprite_assets.rs` 验证源身份、切片和导入滤波，复用当前图集页或源图的基础层 CPU Alpha。图集页无法读取或无法保留切片布局时走源图，并在 `SpriteSampling::SourceFallback` 附上原因。
- `crates/me-ui/src/image_mask.rs` 与 `crates/me-ui/src/image_mask/tests.rs` 复用现有半纹素采样，增加 Image Sliced 的九宫子块钳制入口。Tiled 尾片继续取原始完整子块，UiMask 继续使用绘制的采样边界。
- `crates/me-ui-bridge/src/canvas_mask.rs`、`crates/me-ui-bridge/src/lib.rs` 与 `crates/me-ui-bridge/src/canvas_mask/alpha_tests.rs` 从现有 Editor Game 和 Player 同步点发布并验证快照。

## 输入接入

`CanvasMaskAssets::image_alpha(world, image)` 读取当前发布。布局可克隆 `CanvasImageAlphaSnapshot` 固定一个版本。`source` 提供源切片、边框、PPU 和 `Nearest`／`Linear` 导入滤波，`backing` 提供采样纹理的尺寸与裁切位置，`sampling` 报告 `Source`、`Atlas` 或 `SourceFallback`，`version` 在该快照更新时递增。用 `observe_quad(point, quad, mode)` 对实际目标几何取样，结果中的纹素坐标以源图为准。Tiled 超限后按 `Sliced` 求值，普通 Tiled 尾片传 `Tiled`。

失败返回 `EmptyBinding`、`Unpublished`、`AssetIndex` 或 `Resolve`，其中 `Resolve` 细分身份及源缺失、坏切片和 Alpha 不可读。缺图恢复后下次同步发布新版本。缺页回退而源可读时仍有样本，原因在 `sampling` 中。首次遇到未知路径和无法解析的非零 GUID 时会重新扫描索引，支持 GUID 迁移后立即恢复。

## 定向检查与待测项

| 命令 | 范围 | 结果 |
| --- | --- | --- |
| `cargo test -q -p me-ui -p me-ui-bridge --lib source_alpha` | AH-02 采样真值、反转绘制绑定滤波、图集回退、版本及失效恢复、Sliced 与 Tiled 钳制 | 重跑 2 通过、0 失败，退出码 0。首轮编译退出 101，修复快照发布中的 `E0308`，并刷新共享增量缓存中旧依赖的源码输入。 |
| `cargo test -q -p me-ui --lib image_mask::tests` | `CpuMaskSampler` 源子块和既有 UiMask 采样契约 | 直接运行首轮已生成的 `me_ui` 测试二进制，5 通过、0 失败，退出码 0。 |
| `git diff --check` | 补丁空白检查 | 通过，退出码 0 |

共享增量缓存跨工作树复用时，如果编译报告找不到已存在的新增接口，在 `crew-build -- powershell.exe -NoProfile -NonInteractive -File <脚本>` 的脚本内，先对上述变更的 Rust 文件执行 `(Get-Item -LiteralPath $file).LastWriteTimeUtc = [DateTime]::UtcNow`，再从同一个工作目录执行表中的双包命令。本次重跑通过这种方式触发增量重编译。

原始回执位于 `tmp/docs-artifacts/subtask_d68cf295/`，包括 `source-alpha-first-build.json`、`image-mask-sampler-tests.txt`、`source-alpha-retest.txt` 和 `source-alpha-retest-build.json`。重跑测试输出的 SHA-256 为 `ecf7806960664a5040fb182641ccf057dc4b1c2d55aaebf5121b47ab1891bd87`。

资源发布用例使用无窗口 GPU，夹具生成于同一目录并在用例退出时清理。绘制滤波反转通过测试夹具直接覆写绘制绑定复现。双端端到端输入回放及跨包遮罩回归留待集成批次。
