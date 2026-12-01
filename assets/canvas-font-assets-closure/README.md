# Canvas 字体打包闭包夹具

从本目录打开独立工程。它使用仓库中的 CC0 原创几何字体，二进制来源及 SHA-256 见 [逐文件清单](font-closure.json)。同一几何字体在不同项目路径使用不同 GUID，用来验证打包按路径收集。

| 见证 | 作者数据 | 预期 |
| --- | --- | --- |
| 工程主槽与回退槽 | `ProjectSettings/FontSettings.ron` 的 `default_font`、`fallback_fonts[0]` | `ProjectPrimary.ttf`、`ProjectFallback.ttf` 及侧车入包 |
| 非激活场景实体 | `assets/scenes/Main.mscene.ron` 的实体 `41`，`active: false` | `InactiveText.ttf` 及侧车入包。该实体的回退槽通过主字体 GUID 和旧路径再引用一次主字体，清单保留两处来源 |
| 仅 Prefab 引用 | `assets/prefabs/Label.prefab.ron` 的实体 `99` | `PrefabOnly.ttf` 及侧车入包 |
| 游离字体 | `assets/scenes/Dormant.ttf` 位于场景目录 | 字体及侧车均排除 |

在隔离副本上使用与 `15de481` 同源的 `me-cli`。三个命令预期均退出 `0`。

```text
me-cli cook <工程副本>
me-cli build <工程副本> --target windows --out <空输出目录>
me-cli build <工程副本> --target web-wasm --out <另一空输出目录>
```

Windows `build-manifest.ron` 的 `fonts_packaged` 为 `4`，`font_bytes` 为 `57568`。两端的纳入集合均为这四对字体与侧车及一份原字节配置。WebGPU `mengine-web-manifest.json` 中这九项的 `required` 与 `vfs` 均为 `true`。运行现有闭包回归使用 `cargo test -p me-cli --locked --offline -q --test font_pack`。
