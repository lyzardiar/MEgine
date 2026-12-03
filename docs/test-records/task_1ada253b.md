# task_1ada253b｜2D 复合碰撞体冻结 Editor 离屏视觉走查

本次只新增本记录。依据 [功能规格 §4、CO-03～07](../designs/composite-collider-2d.md) 与 [Scene／Inspector UE §1～3](../designs/composite-collider-2d-ue.md)，复用 QA 交接的 Windows x64 MSVC Release Editor。冻结候选的 CO-07 作者路径通过，CO-06 的删除回退和撤销恢复可辨。凹域、孔、岛及 CO-06 其余转换缺同源 Scene 离屏证据，整项视觉门禁未签收。

## 候选与实测证据

以下 QA 候选和归档路径相对于共享仓根 `G:/work/github/MEgine`。

- QA 清单为 `tmp/docs-artifacts/composite-collider-2d/task_a8ed49a2/release-c9ed044/candidate.json`，SHA-256 `04bdeff5d5fd8c725513c246a4467543b401945e5cbdb5f4b3667f9ce72f96d0`。提交 `c9ed04447f2ac1ee03748e9bb09f2f407241d268` 的 Git tree、QA 构建前输入和构建退出码 `0` 对账一致。
- Editor 为 `target/candidate-validation/c9ed04447f2ac1ee03748e9bb09f2f407241d268/windows-x64-release/me-editor.exe`，运行前后 SHA-256 均为 `81bb818b4b8c55eb07909079c0abacbeb972cc8c390750b3e3d9b01d1e2da3be`。QA 种子清单 SHA-256 `7f29f3c01c372f4e202d9ca7cfac7596ff86c176395b06f8c6f84d49141d512f`，本次实际生成的 `project/author-source.mscene.ron` SHA-256 `067e2b18bd405f31c56dd2376c4d1fb5a7c0d376461b76313be3d290712e89b1`。
- 本次共享归档目录为 `tmp/docs-artifacts/composite-collider-2d/task_1ada253b/`。同级的 `c9ed044-20261203-124828-execution.json` 记录参数、工作目录、实际退出码 `0` 和日志指纹。子目录 `c9ed044-20261203-124828/` 有 18 张 `880×640` PNG、实际夹具和 `editor-author-receipt.json`，回执 SHA-256 `f83947bab032e00fa465efb423cfd13896d63f5604e411c6329538f20e70fd60`。共享副本 30 个文件逐个对账，校验退出 `0`，同级的 `c9ed044-20261203-124828-evidence-sha256.json` SHA-256 `351b23d1c952dbd63f97c095291fec6fa6da1ec47ec4aba949f4a57ec007b427`。

## 逐项判定

| 用例 | 实测判定 |
| --- | --- |
| CO-03 凹域 | 缺证。冻结入口只生成 CO-07 夹具的矩形发布环。需补 U 形开口完整可见、开口无封边、顺逆 Polygon 与镜像的对照帧和对应点／射线探针。 |
| CO-04 孔 | 缺证。需补同帧实线外环、虚线孔和 `Hole` 标签，对照孔心空及孔边命中，再缩放一档验证线型。 |
| CO-05 岛 | 缺证。需补隔离／点接触两帧，分别可辨两组岛标签及独立闭环，并对照接触点只返回组一次。曲边夹具及去色缩放帧也缺证。 |
| CO-06 回退 | 删除／撤销通过。抽检原图 `10-deleted-missing.png`（序号 103，SHA-256 `6acb7c374bce9e1b94e04092ed830b5b879c2e0f74bef2e40c33b9c4e72a1cba`）可见点划线、`Independent fallback`、`Group missing` 和 `Missing group #101`。组 #101 无发布环，来源 #103 恢复独立。长来源标签末尾省略，图例完整保留回退类别及原因。抽检 `11-undo-original-id.png`（序号 106，SHA-256 `0c4bcd417055cb994b14c349025c3c59951cbd3da279a352e15bbe3a7f968c4b`），同一组 #101 恢复第 3 代实线外环，点划线撤下，来源 #103 重新接管。`02-batch-applied` 到 `03-source-outline` 的记录由仅外环变为外环及作者点线；Sensor 选项被拒且历史不变。仍缺禁用、构建失败、下次发布恢复及失败旧代撤下的连续帧与句柄证据。 |
| CO-07 归组与撤销 | 冻结 Editor 内置 `CO-UE-03`、`CO-07.legacy`、`CO-07.tilemap-slot` 共 3 通过、0 失败。批量确认、换组、清除、删除各有一笔撤销；定位、同值、Esc 和拒绝不入栈。定位成员 #104／组 #101；#104 换到 #102，清除后恢复为独立 #104。删除后同名组未接管 #103，撤销恢复原 #101；新 RON/BIN 重开保持缺失 ID。Play 中修改入口挡住中心输入和 Tab，定位仍可用；Stop 历史恢复到 `[4,1]`。Tilemap 的物理槽探针通过，原始日志报 Sprite 源或 sidecar 缺失，Tilemap 贴图观感未纳入通过项。 |
| CO-07 200 px 操作区 | `InspectorBody` 实测宽 200 px。批选、定位成员、定位组、换组、清除和作者轮廓共 9 次命中采样。6 类按钮实际裁剪区均为 `184×24 px`，中心和图标同节点，左边界外 1 px 不命中按钮。长成员名实测折为 3 行，行宽 161、142、129 px。缺长构建失败原因的滚动、折行和裁剪样本。 |

## 离屏复跑

在任务仓根运行。正式复验保留 `--nographics`，使用新的输出目录，先核对 Editor SHA-256。

```powershell
$candidate = Get-Content -Raw -LiteralPath 'G:/work/github/MEgine/tmp/docs-artifacts/composite-collider-2d/task_a8ed49a2/release-c9ed044/candidate.json' | ConvertFrom-Json
$editor = $candidate.artifacts.'me-editor'.path
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $editor).Hash -ne $candidate.artifacts.'me-editor'.sha256) { throw 'Frozen Editor SHA-256 mismatch' }
$output = "tmp/docs-artifacts/composite-collider-2d/task_1ada253b/rerun-$([guid]::NewGuid().ToString('n'))"
$run = Start-Process -FilePath $editor -ArgumentList @('--nographics', '--verify-composite-collider-2d', $output, '--composite-collider-capture') -WindowStyle Hidden -PassThru -Wait
$run.ExitCode
```

上述参数可复现 CO-07 全序列；核对删除、撤销及同名对照的 `10-deleted-missing.png`、`11-undo-original-id.png`、`12-same-name-not-rebound.png`、`12b-undo-after-same-name.png`，并用回执的 `inspector-hit`、`frame_sequence` 与发布代次对账。

## 移交制作人

`git merge-base --is-ancestor 826a652 c9ed044` 返回 `1`。留存候选有 CO-07 作者入口；`826a652fb35de4394a3de789ba01fa2e6ca7cacc` 的增强入口会另外输出固定步记录，抓帧仍沿作者支路。通用 `--capture-editor` 的场景文档加载路径重置到 3D，冻结版该入口没有打开 2D Scene 的参数，本次未用它取证。请制作人安排程序把 CO-03～06 的共用夹具接入固定 2D 正交抓帧，包含 `1280×720`、`880×640` 的 200 px 停靠、缩放及去色对照，补长失败原因实测。共享验证单冻结含补齐入口的同源 Windows x64 Release Editor 和 `candidate.json`，随后把上方命令的清单路径切到新候选复跑，对账 CO-03～06 各帧的稳定 ID、发布代次、线型及真实查询，并复核 CO-07。当前任务未触发编译、Player 或跨包回归。
