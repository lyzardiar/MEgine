param(
    [Parameter(Mandatory = $true)][string]$Editor,
    [string]$Output = "tmp/docs-artifacts/task_6fde7284/inspector-$(Get-Date -Format 'yyyyMMdd-HHmmss')",
    [switch]$ParticleReplay,
    [switch]$PrefabReplay
)

$ErrorActionPreference = 'Stop'
$editorPath = (Resolve-Path -LiteralPath $Editor).Path
New-Item -ItemType Directory -Path $Output | Out-Null
$outputPath = (Resolve-Path -LiteralPath $Output).Path
Get-FileHash -LiteralPath $editorPath -Algorithm SHA256
& $editorPath --engine-info
if ($LASTEXITCODE -ne 0) { throw "Engine info failed with exit $LASTEXITCODE" }

$samples = @(
    @{ File = 'transform'; Entity = 'HeroSphere' },
    @{ File = 'sprite'; Entity = 'GemWest_FlipX'; Scene = 'assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron' },
    @{ File = 'particles'; Entity = 'MainEmitter'; Scene = 'assets/particles-2d/scenes/Main.mscene.ron' }
)
foreach ($size in @(@{ Viewport = 1600; Inspector = 368 }, @{ Viewport = 873; Inspector = 200 })) {
    foreach ($sample in $samples) {
        $frame = Join-Path $outputPath "$($sample.File)-$($size.Inspector).png"
        $capture = @('--capture-editor', $frame, '--width', "$($size.Viewport)", '--height', '900', '--dpi-scale', '1', '--layout', 'default', '--select', $sample.Entity)
        if ($sample.Scene) { $capture += @('--mscene', $sample.Scene) }
        & $editorPath --nographics @capture
        if ($LASTEXITCODE -ne 0) { throw "Capture failed for $($sample.Entity) at $($size.Inspector) px with exit $LASTEXITCODE" }
    }
}
if ($ParticleReplay) {
    & $editorPath --nographics --verify-particles-2d-narrow (Join-Path $outputPath 'particle-replay')
    if ($LASTEXITCODE -ne 0) { throw "Particle replay failed with exit $LASTEXITCODE" }
}
if ($PrefabReplay) {
    & $editorPath --nographics --verify-prefab-overrides (Join-Path $outputPath 'prefab-positive-control')
    if ($LASTEXITCODE -ne 0) { throw "Prefab replay failed with exit $LASTEXITCODE" }
}
Get-ChildItem -LiteralPath $outputPath -Filter '*.png' | Get-FileHash -Algorithm SHA256
