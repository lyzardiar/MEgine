param(
    [string]$Editor = './target/release/me-editor.exe',
    [string]$Player = './target/release/me-player.exe',
    [switch]$Plan
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot/../..").Path
if ((Get-Location).Path -ne $repo) { throw 'Run capture.ps1 from the fixed candidate repository root.' }

$data = Get-Content -Raw -Encoding UTF8 "$PSScriptRoot/replay.json" | ConvertFrom-Json
$runId = if ($Plan) { 'plan-preview' } else { [guid]::NewGuid().ToString('N') }
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/physics-3d-joints' $runId
$editorProof = Join-Path $proof 'editor'
$project = Join-Path $editorProof 'project'

function Invoke-Capture {
    param([string]$Executable, [string[]]$Arguments, [string]$Log)
    if ($Plan) {
        Write-Output ('& "{0}" {1}' -f $Executable, (($Arguments | ForEach-Object { '"{0}"' -f $_ }) -join ' '))
        return
    }
    $PSNativeCommandUseErrorActionPreference = $false
    & $Executable @Arguments *> $Log
    $exitCode = $LASTEXITCODE
    if ($exitCode -ne 0) { throw "$Executable exited $exitCode. See $Log" }
    Write-Output "OK $Log"
}

if (-not $Plan) {
    $binaries = Get-FileHash -LiteralPath $Editor, $Player -Algorithm SHA256
    $null = New-Item -ItemType Directory -Path $proof -Force
    $binaries | Select-Object Path, Hash | ConvertTo-Json | Set-Content -Encoding UTF8 (Join-Path $proof 'binaries.json')
}

Invoke-Capture -Executable $Editor -Arguments @('--nographics', '--verify-physics-3d-joints', $editorProof) -Log (Join-Path $proof 'editor.log')

if (-not $Plan) {
    foreach ($scene in $data.scenes.PSObject.Properties.Value) {
        foreach ($path in @($scene, "$scene.meta")) {
            $authored = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
            $staged = (Get-FileHash -LiteralPath (Join-Path $project $path) -Algorithm SHA256).Hash
            if ($authored -ne $staged) { throw "Staged fixture differs at $path" }
        }
    }
}

foreach ($state in $data.capture.states) {
    $scene = $data.scenes.($state.scene)
    foreach ($size in $data.capture.sizes) {
        $width, $height = $size
        $tag = "$($state.tag)-$($height)p"
        $png = Join-Path $proof "$tag.png"
        Invoke-Capture -Executable $Player -Arguments @(
            '--project', $project, '--scene', $scene, '--frames', "$($state.frame)",
            '--width', "$width", '--height', "$height", '--headless-capture', $png
        ) -Log (Join-Path $proof "$tag.log")
        if (-not $Plan -and -not (Test-Path -LiteralPath $png -PathType Leaf)) { throw "Missing capture $png" }
    }
}
