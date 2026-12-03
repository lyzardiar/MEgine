# task_40a99dea｜Installs 离线安装与恢复反馈走查

按 [离线安装规格 §4 与 HI-07](../designs/native-hub-offline-engine-install.md#4-入口反馈与回执) 复用 QA 冻结的 Windows x64 Release Hub。**HI-07 离屏界面树、输入与 CLI 事务对账通过。** 正式 A、B 包各跑一次，各 10 项通过、退出 0。此次只新增本记录。HI-01／02 的常规身份断网验收仍由共享 QA 补证。

## 逐项判定

下列 CLI 路径相对 QA 候选目录 `tmp/docs-artifacts/testing-batches/hub-offline-install/task_43064184/release-c19addab/`。

| 项目 | 冻结 Hub 离屏判定 | 同候选 CLI 证据 |
| --- | --- | --- |
| 双构建与角色标记 | 两次均命中真实登记的 `hub-offline-fce6b82-a`、`hub-offline-fce6b82-b`，两张卡分别呈现 build ID，版本均为 `2.0.0-alpha.0`。两包预览显示包身份、Windows x86_64、Editor／CLI／Player、源文件和安装目标。不确认即预览无安装。双卡探针核验三角色状态；冻结源码用同一状态生成每个角色的 `Verified` 文本徽章。 | `online-ab-2/import-A.out`（`6a5a06910a3adfb974c7c6f4da021459`）和 `import-B.out`（`903427dc41110bcd27b708f1708ca271`）均为 `Registered / Installed`、退出 0，安装根不同。 |
| 进度与角色校验 | 读到 `32 B / 128 B` 时填充为 25%，角色校验显示 `Verifying engine roles`。此 UI 文案对应事务的 `Extracting` 后段，完成校验后进入 `Verified`。 | `hi-phases-3hp_wxeg/receipt.json` 的 `cancel-extracting` 样本记录 `14,434 / 154,955,965` 字节，`cancel-verified` 样本为总字节完整。 |
| 取消门控 | 解压中 Cancel 可聚焦，Space 取消。发布中 Cancel 无可操作命中、退出 Tab 顺序，直接激活和 Esc 均未送达取消；Projects 与 Installs 仍可切换，回到 Installs 可浏览已登记卡。 | `hi-phases-3hp_wxeg/cancel-{extracting,verified}.out` 均 `Cancelled / RemovedStaging`、退出 6。 `cancel-registered.out` 在 `cancellable: false` 后保持 `Registered / Installed`、退出 0。 |
| 失败定位 | 离屏故障夹具显示失败阶段、`EnginePackageIntegrityMismatch` 和 `payload/editor.exe`。冻结 Hub 的生产映射直接把事务回执的阶段、错误和关联路径交给此面板。 | `hi-validation-pzmhsb67/same-size.out` 为 `Extracting / EnginePackageIntegrityMismatch`，实际损坏文件是暂存目录内的 `me-player.exe`。 `role-identity.out` 为 `Extracting / EngineIdentityMismatch`，记录期望 A、实报 B 的 Player。两者均退出 4 并 `RemovedStaging`。 |
| 恢复与重试 | 注入 `EngineInstallRecoveryRequired` 后导入与 Retry 禁用，Recover 可用。Tab 到 Recover、Enter 后显示恢复结果，Retry 返回包预览，显式确认后回到 Installed。 | `hi-phases-3hp_wxeg/kill-{extracting,renamed,registered}-recover1.out` 分别 `RemovedStaging`、`RolledBack`、`Completed`，均退出 0。对应 `-retry.out` 分别 `Installed`、`Installed`、`AlreadyInstalled`，均退出 0。 |
| 200 px 与焦点 | 两包目标路径各换 4 行，逐行宽度检查和 Install／Cancel 可操作性通过。常规尺寸 Tab 可达 Import，边框有焦点色，Enter 进入路径输入；包预览初始聚焦 Cancel，发布期间取消退出焦点序列。 | 键盘与窄栏由离屏 UI 自检验证，事务行为沿用上列实际回执。 |

冻结离屏入口保留实际包预检和登记读取，用可控场景驱动 UI 事务状态。它输出 RON 和布局／输入判定，覆盖预览角色文字及真实卡的角色状态。双卡徽章的最终像素、长路径完整显示和窄栏焦点环像素未由该入口取证。真实发布和恢复结果来自上述独立 CLI 事务。未启动桌面 GUI、未重建发行包。

## 候选、指纹与复跑

Hub 源提交 `c19addab1bb26a0352293209c81bcb09cdb77ccb` 包含 `c48f621`，构建退出 0。候选清单 SHA-256 `2ca7025fe3666da37575c4edb2e0bf2681263e972d09a26b3d10ee6e8cb56c50`，Hub SHA-256 `f5b13f871da98dadff5c352b1c28c87ee123b2a052b334cbd9711dfd732edee9`。正式 A／B 包 SHA-256 分别为 `af4fb490519a6f27fd7c62ee89df64957d64d85ace0a6525b69d713cb94881db`、`ff94e7667926c072c3d050024b63b781771ab406ecf90bbf63330fd99b4ad1e9`。两次各使用独立 state-dir，仅复制 QA 已验证的 A／B 专用 `hub_projects.ron`，继续引用原冻结安装根；种子和原在线登记前后指纹一致。A 结果与制作人正式双卡回执及历史报告逐字节一致。

本次原始证据在共享仓 `tmp/docs-artifacts/testing-batches/hub-offline-install/task_40a99dea/hi07-20261203-151541/`。含 `A/report/hub-offline-ui.ron`、`B/report/hub-offline-ui.ron`、两份 `hub.log` 与执行索引。 `execution.json` SHA-256 `35a309ee6fe3575dfc73246689ae07953f565d4d04582a5ff4736d590c590e98`。 `python -B <该证据目录>/check-cli-ui.py` 复核 13 条 CLI 事务及两份 UI 回执，实际退出 0；`cli-ui-crosscheck.json` SHA-256 `29435652ed29f1b445a9821880a214cf4a52208e67e31056cbabb05d593d66e2`。完整 QA 验收范围及断网缺证见 [task_43064184](task_43064184.md)。

同候选离屏复跑如下。命令使用新目录，验证结果写入各档的 `report/hub-offline-ui.ron`。

```powershell
$base = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/hub-offline-install'
$qa = "$base/task_43064184/release-c19addab"
$candidate = Get-Content -Raw -LiteralPath "$qa/candidate.json" | ConvertFrom-Json
if ((Get-FileHash -LiteralPath $candidate.hub.path).Hash -ne $candidate.hub.sha256) { throw 'Hub SHA-256 mismatch' }
$out = "$base/task_40a99dea/rerun-$([guid]::NewGuid().ToString('n'))"
foreach ($label in 'A', 'B') {
    $package = $candidate.packages.$label
    if ((Get-FileHash -LiteralPath $package.path).Hash -ne $package.sha256) { throw "Package $label SHA-256 mismatch" }
    $state = New-Item -ItemType Directory -Path "$out/$label/state" -Force
    Copy-Item -LiteralPath "$qa/producer-ui-official-ab-20261203-130755/state/hub_projects.ron" -Destination $state.FullName
    $args = @('--state-dir', $state.FullName, '--verify-hub-offline-ui', $package.path, "$out/$label/report")
    $run = Start-Process -FilePath $candidate.hub.path -ArgumentList $args -WindowStyle Hidden -Wait -PassThru
    if ($run.ExitCode -ne 0) { throw "HI-07 package $label exited $($run.ExitCode)" }
}
```
