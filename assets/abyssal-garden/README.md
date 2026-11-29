# 深海花园 Abyssal Garden

从左侧海带林出发，沿沙道穿过中央岩拱和鲸尾石雕，再向东北进入发光的玄武岩溶洞。整个场景由 `scenes/Main.mscene` 加载。出生镜头使用场景唯一的 `Main Camera`。

## 在编辑器打开

1. 在仓库根目录运行 `cargo run --locked --release -p me-editor`。
2. 在 Project 面板打开 `abyssal-garden` → `scenes`，选中 `Main.mscene`，在 Inspector 点击 **Open Scene**。
3. 在 Scene 视口中按住鼠标右键转向，配合 `W/A/S/D` 移动，沿沙道穿越岩拱。重新打开 `Main.mscene` 即回到出生视角。

## 固定机位

坐标为米，依次是 X、Y、Z。垂直视场角为 56°。

| 机位 | 位置 | 目标 | 检查画面 |
| --- | --- | --- | --- |
| 出生镜头 `Main Camera` | `-4.0,5.2,16.0` | `1.5,8.8,-18.0` | 左侧海带、中央岩拱和拱后右下方的紫洞微光 |
| `Cam_01_KelpForest` | `-22.0,3.8,4.0` | `-14.0,12.5,-20.0` | 海带华盖、水面焦散、穿林光束及蝠鲼 |
| `Cam_02_RockArch` | `0.5,4.4,8.0` | `0.0,9.6,-18.0` | 岩拱门洞、鲸尾石雕、两侧海带及远处紫光 |
| `Cam_03_PurpleCave` | `6.5,4.2,-26.0` | `16.5,6.8,-47.0` | 青色天窗光、洞口崖眉、紫色海绵及品红地被 |

从仓库根目录在 PowerShell 运行：

```powershell
cargo build --locked --release -p me-editor
$editor = '.\target\release\me-editor.exe'
$scene = 'assets/abyssal-garden/scenes/Main.mscene'
$output = 'tmp/docs-artifacts/abyssal-garden'
$viewport = @('--mscene', $scene, '--viewport-only', '--width', '1920', '--height', '1080')
& $editor --capture-editor "$output/00-spawn.png" @viewport
& $editor --capture-editor "$output/01-kelp-forest.png" @viewport --cam-pos '-22.0,3.8,4.0' --cam-target '-14.0,12.5,-20.0'
& $editor --capture-editor "$output/02-rock-arch.png" @viewport --cam-pos '0.5,4.4,8.0' --cam-target '0.0,9.6,-18.0'
& $editor --capture-editor "$output/03-purple-cave.png" @viewport --cam-pos '6.5,4.2,-26.0' --cam-target '16.5,6.8,-47.0'
```

## 资源与检查

场景、网格、纹理、HDRI 和材质均由仓库内的 `scripts/build-abyssal-garden.py` 使用固定种子生成。编辑器加载提交的资产即可运行。重新生成需要 Python 3.10 或更新版本以及 NumPy、Pillow。

```powershell
python scripts/build-abyssal-garden.py
python scripts/build-abyssal-garden.py --check
```

`--check` 仅需 Python 标准库。它按场景包路径规则检查引用、侧车配对和 GUID，统计实例面数及唯一网格顶点和索引字节数。发现问题时报告路径并以非零退出码结束。
