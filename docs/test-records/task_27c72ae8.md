# task_27c72ae8｜区域定向力冻结候选视觉走查

依据 [区域定向力 §3、AF-04](../designs/physics-2d-area-force.md) 和 [Inspector 与 Scene 视觉图例](../designs/physics-2d-area-force-ue.md)，使用 [QA 冻结候选](task_bf15c973.md) 完成走查。本次画面及复用树测试覆盖的用例通过，未发现可复现视觉偏差。

## 候选与证据

- Windows x64 MSVC Release，集成提交 a0bd5b8f71d9b4b527266d8ebc8c18cc114dd0b9。主工作区 tmp/shared-release-candidates/a0bd5b8/candidate.json 及两份二进制的 SHA-256 均重新核对，与 QA 记录一致。清单为 734e5c83797928e2313377d0f027a0f7ff61aa18a4e75a01817542cfebd7a655，Editor 为 ee8deee454142ccd8e4ce9c6fc1f32bad024c1a07736818dc42b1d146bd45b07，Player 为 e533ae89624398c1eb60605240f7319d429f83dc9afb0d7d10f1e9a1c4076b89。
- 新增 13 张冻结 Editor 离屏帧，含四张移除施力组件的投影参照帧。每次抓帧退出 0，DPI 比例 1，Vulkan 后端。复用 QA 的 Ready、零力、缺 Collider、停靠 Game 和 Player F1 画面。本次未重新构建。
- G:/work/github/MEgine/tmp/docs-artifacts/task_27c72ae8/ 保留新增场景、原始帧、日志、退出码、缩图、OCR 文本和像素断言。audit.json 的 SHA-256 为 704bcf642bdb96b34bcca40b0fecef8c7a59be1e840d586a8e1fb86e296cc25d。复用证据位于同一 tmp/docs-artifacts/ 下的 task_bf15c973/、subtask_f17693e3/。

## 逐项判定

| 用例 | 判定与证据 |
| --- | --- |
| AF-04 布局 | **通过。** Default 停靠布局下，窗宽 1600、1221、873 对应 Inspector 368、280、200 逻辑 px，均为 1120 px 高。宽栏及紧凑栏核对 Direction (°)、Force (N)、Affected Layers、90、60、层 2 与 Ready 文案。200 px 帧核对卡片标题、数值、掩码和 Ready，字段堆叠、单位与命中区按已有树断言确认。证据为 inspector-368.png、inspector-280.png、inspector-200.png 与 ocr.txt。 |
| AF-04 键盘与掩码 | **通过，复用无窗口 UI 树。** [Inspector 记录](subtask_5ce8ba39.md) 的 3 项定向测试退出 0，覆盖正逆 Tab、折叠跳过、Layer 31、取消回焦、Apply 单事务和删除入口。 |
| AF-04 状态与箭头 | **通过。** Ready 为青色实线。组件停用、0 N、Nothing 均为灰色虚线并保留 Sensor 轮廓。像素审计在相同箭杆采样线上验证连续实线与虚线明暗间隔。缺 Collider 帧显示诊断和修复提示，箭头隐藏。五种状态文案由冻结帧核对。Collider 停用、实心、无效几何、祖先停用及状态优先级复用 [Inspector 记录](subtask_5ce8ba39.md) 和 [Scene 树测试](subtask_05b30800.md)。 |
| AF-04 偏移与镜像 | **通过。** 世界锚点为 (3.5, 5) / 120° 和 (3, 2) / 300°。逐帧用同相机、同几何的参照图提取 Sensor 轮廓中心，再取施力帧新增的青色箭头像素。四组在中心约 1.4 像素内起笔，沿预期方向到达 36 px 尖端的误差小于 1 px。自动化光栅容差为 2 px。 |
| AF-04 Game 与 Player | **通过。** 停靠 Game 的审计矩形内检出 5,183 个橙色目标像素，青色线框、青色箭头和灰色停力箭杆色均未检出。QA 的 Player Box/Concave F1 分别渲染 6,006 / 6,084 个目标像素，箭头与线框像素均为 0。最大化 Game、取消选择、Gizmos 关闭和 Scene 3D 复用 [Scene 树测试](subtask_05b30800.md) 的 5 通过、0 失败记录。 |
| AF-04 作者流程 | **通过，复用冻结作者探针。** 添加、字段提交、撤销重做、保存重开、Play 删除后 Stop 恢复及旧档见 [QA 记录](task_bf15c973.md) 与 editor/af04-authoring.json。 |

屏幕像素以全图左上角为原点，最远箭头像素沿理论方向投影。

| 场景 | 相机距离 | 轮廓中心 | 最远投影 |
| --- | ---: | --- | ---: |
| 偏移 | 20 | (770.5, 292) | 36.96 px |
| 偏移 | 40 | (763, 320) | 36.71 px |
| 镜像 | 20 | (756, 377) | 36.71 px |
| 镜像 | 40 | (756, 363) | 35.85 px |

## 复现

从任务工作树执行。临时场景及审计脚本在主工作区证据目录。

~~~powershell
$root = 'G:/work/github/MEgine'
$out = "$root/tmp/docs-artifacts/task_27c72ae8"
$editor = "$root/tmp/shared-release-candidates/a0bd5b8/me-editor.exe"
$fixture = 'assets/physics-2d-area-force/assets/scenes/Main.mscene.ron'

foreach ($state in 'disabled', 'empty') {
    & $editor --capture-editor "$out/$state.png" --mscene "$out/$state.mscene.ron" --select 'Directional Sensor' --width 1600 --height 900 --dpi-scale 1
}
foreach ($entry in @(@(200,873), @(280,1221), @(368,1600))) {
    $panel,$width = $entry
    & $editor --capture-editor "$out/inspector-$panel.png" --mscene $fixture --select 'Directional Sensor' --width $width --height 1120 --dpi-scale 1
}
foreach ($distance in 20, 40) {
    foreach ($scene in 'offset', 'offset-reference', 'mirror', 'mirror-reference') {
        $suffix = if ($distance -eq 40) { '-40' } else { '' }
        & $editor --capture-editor "$out/$scene$suffix.png" --mscene "$out/$scene.mscene.ron" --select 'Directional Sensor' --width 1600 --height 900 --dpi-scale 1 --cam-pos "3,3,$distance" --cam-target '3,3,0'
    }
}
python -B "$out/audit.py"
~~~

抓帧与像素审计均退出 0，审计输入包含留存的 ocr.txt。git diff --cached --check 和 git diff --cached --name-status -- docs 均退出 0。本次只提交该走查记录。覆盖边界为冻结画面静态对照加输入路由树测试，未采样其他 DPI 或冻结件键盘逐帧回放。
