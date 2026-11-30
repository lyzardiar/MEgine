<#
.SYNOPSIS
Replays the Canvas auto-layout acceptance against one built Editor/Player candidate.
.EXAMPLE
pwsh -File scripts/verify-canvas-auto-layout.ps1 -Editor D:/candidate/me-editor.exe -Player D:/candidate/me-player.exe
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Editor,
    [Parameter(Mandatory)][string]$Player
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$editorExe = (Resolve-Path -LiteralPath $Editor).ProviderPath
$playerExe = (Resolve-Path -LiteralPath $Player).ProviderPath
$root = Split-Path -Parent $PSScriptRoot
$run = Join-Path $root ('tmp/docs-artifacts/testing-batches/canvas-auto-layout/' + [Guid]::NewGuid().ToString('N'))
$editorOut = Join-Path $run 'editor'
$main = 'assets/canvas-auto-layout/scenes/Main.mscene.ron'
$overlap = 'assets/canvas-auto-layout/scenes/Overlap.mscene.ron'
$results = [System.Collections.Generic.List[string]]::new()
$failed = 0
New-Item -Path $run -ItemType Directory | Out-Null
Add-Type -AssemblyName System.Drawing

function Invoke-CaptureProcess([string]$Exe, [string[]]$Arguments, [string]$Log) {
    # Preserve the process result even when a native child writes to stderr.
    $PSNativeCommandUseErrorActionPreference = $false
    & $Exe @Arguments *> $Log
    if ($LASTEXITCODE -ne 0) { throw "exit $LASTEXITCODE (see $(Split-Path -Leaf $Log))" }
}

function Assert-Pixel([System.Drawing.Bitmap]$Image, [int]$X, [int]$Y, [string]$Hex, [bool]$Equal = $true) {
    $value = $Image.GetPixel($X, $Y).ToArgb().ToString('X8')
    $want = "FF$Hex"
    if (($value -ceq $want) -ne $Equal) {
        $comparison = if ($Equal) { 'expected' } else { 'unexpectedly equals' }
        throw "pixel ($X,$Y) = #$value, $comparison #$want"
    }
}

function Assert-Box([System.Drawing.Bitmap]$Image, [int]$X, [int]$Y, [int]$W, [int]$H, [string]$Hex) {
    # Counted in target pixels. Scan the central axes and the four immediately adjacent exterior samples.
    $midX = $X + [int][Math]::Floor($W / 2)
    $midY = $Y + [int][Math]::Floor($H / 2)
    for ($px = $X; $px -lt $X + $W; $px++) { Assert-Pixel $Image $px $midY $Hex }
    for ($py = $Y; $py -lt $Y + $H; $py++) { Assert-Pixel $Image $midX $py $Hex }
    Assert-Pixel $Image ($X - 1) $midY $Hex $false
    Assert-Pixel $Image ($X + $W) $midY $Hex $false
    Assert-Pixel $Image $midX ($Y - 1) $Hex $false
    Assert-Pixel $Image $midX ($Y + $H) $Hex $false
}

function Assert-MainBoxes([System.Drawing.Bitmap]$Image, [int]$Width, [int]$Height, [bool]$Activated) {
    Assert-Box $Image 38 34 100 32 'DC2626'
    Assert-Box $Image ($Width - 48) 24 24 24 'EAB308'
    Assert-Box $Image ($Width - 118) 34 80 32 '2563EB'
    if ($Activated) {
        Assert-Box $Image 146 34 100 32 '7C3AED'
        Assert-Box $Image 254 34 260 32 '16A34A'
    } else {
        Assert-Box $Image 146 34 ($Width - 272) 32 '16A34A'
    }
    for ($i = 0; $i -lt 5; $i++) {
        $cols = if ($Width -eq 640) { 5 } else { 3 }
        $x = 40 + ($i % $cols) * 110
        $y = 90 + [int][Math]::Floor($i / $cols) * 70
        $h = if ($Height -eq 210 -and $i -ge 3) { 20 } else { 60 }
        $color = if ($i -eq 4) { '0891B2' } else { '374151' }
        Assert-Box $Image $x $y 100 $h $color
    }
}

function Assert-PlayerCase($Case) {
    $project = Join-Path $editorOut $Case.Project
    $sourceMeta = Join-Path $root ($Case.Scene + '.meta')
    $copiedMeta = Join-Path $project ($Case.Scene + '.meta')
    if ((Get-FileHash -LiteralPath $sourceMeta).Hash -ne (Get-FileHash -LiteralPath $copiedMeta).Hash) { throw 'scene sidecar bytes/GUID differ' }
    $png = Join-Path $run ($Case.Id + '.png')
    $log = Join-Path $run ($Case.Id + '.log')
    $arguments = @('--project', $project, '--scene', $Case.Scene, '--width', $Case.Width, '--height', $Case.Height, '--headless-capture', $png)
    if ($Case.Click) { $arguments += @('--simulate-click', $Case.Click) }
    Invoke-CaptureProcess $playerExe $arguments $log
    $clicks = @(Select-String -LiteralPath $log -Pattern 'Canvas click: button="([^"]*)" count=(\d+)')
    if ($Case.Hit) {
        if ($clicks.Count -ne 1 -or $clicks[0].Matches[0].Groups[1].Value -cne $Case.Hit -or $clicks[0].Matches[0].Groups[2].Value -ne '1') {
            $eventLines = ($clicks | ForEach-Object Line) -join ', '
            throw "click $($Case.Click) expected $($Case.Hit), got $($clicks.Count) events ($eventLines)"
        }
    } elseif ($clicks.Count) {
        throw "click $($Case.Click) fired $($clicks.Count) unexpected events"
    }
    $bitmap = [System.Drawing.Bitmap]::new($png)
    try {
        if ($bitmap.Width -ne $Case.Width -or $bitmap.Height -ne $Case.Height) { throw "capture is $($bitmap.Width)x$($bitmap.Height)" }
        Assert-Pixel $bitmap $Case.X $Case.Y $Case.Color
        if ($Case.Scene -ceq $main) {
            Assert-MainBoxes $bitmap $Case.Width $Case.Height ($Case.Id -eq 'L7-after')
        } else {
            Assert-Pixel $bitmap 30 30 $Case.LeftColor
            Assert-Pixel $bitmap 90 30 $Case.RightColor
        }
    } finally { $bitmap.Dispose() }
    "click=$($Case.Hit ?? 'none') pixel=($($Case.X),$($Case.Y)) #$($Case.Color)"
}

Push-Location -LiteralPath $root
try {
    Get-FileHash -Algorithm SHA256 -LiteralPath $editorExe, $playerExe | ForEach-Object { $results.Add("SHA256 $($_.Hash) $($_.Path)") }
    foreach ($hostCase in @(
        @{ Id = 'Editor L1-L12'; Flag = '--verify-canvas-auto-layout'; Output = $editorOut; Log = 'editor.log' },
        @{ Id = 'Editor L11 legacy'; Flag = '--verify-canvas-editor'; Output = (Join-Path $run 'legacy'); Log = 'legacy.log' }
    )) {
        $log = Join-Path $run $hostCase.Log
        try {
            Invoke-CaptureProcess $editorExe @('--nographics', $hostCase.Flag, $hostCase.Output) $log
            $results.Add("$($hostCase.Id) PASS")
        } catch {
            $failed++
            $results.Add("$($hostCase.Id) FAIL $($_.Exception.Message)")
        }
    }

    $cases = @(
        @{ Id='L7-before'; Project='project'; Scene=$main; Width=640; Height=360; Click=$null; Hit=$null; X=196; Y=50; Color='16A34A' },
        @{ Id='L7-after'; Project='project'; Scene=$main; Width=640; Height=360; Click='88,50'; Hit='BtnA'; X=196; Y=50; Color='7C3AED' },
        @{ Id='L4-640x360'; Project='project'; Scene=$main; Width=640; Height=360; Click='530,120'; Hit='Card_4'; X=530; Y=120; Color='0891B2' },
        @{ Id='L4-400x300'; Project='project'; Scene=$main; Width=400; Height=300; Click='200,190'; Hit='Card_4'; X=200; Y=190; Color='0891B2' },
        @{ Id='L8-inside'; Project='project'; Scene=$main; Width=400; Height=210; Click='200,170'; Hit='Card_4'; X=200; Y=170; Color='0891B2' },
        @{ Id='L8-outside'; Project='project'; Scene=$main; Width=400; Height=210; Click='200,195'; Hit=$null; X=200; Y=195; Color='13151B' },
        @{ Id='L9-forward'; Project='project'; Scene=$overlap; Width=640; Height=360; Click='60,30'; Hit='Item_1'; X=60; Y=30; Color='E11D48'; LeftColor='2563EB'; RightColor='E11D48' },
        @{ Id='L9-reverse'; Project='overlap-reverse/project'; Scene=$overlap; Width=640; Height=360; Click='60,30'; Hit='Item_1'; X=60; Y=30; Color='E11D48'; LeftColor='E11D48'; RightColor='2563EB' },
        @{ Id='L9-reordered'; Project='overlap-reordered/project'; Scene=$overlap; Width=640; Height=360; Click='60,30'; Hit='Item_0'; X=60; Y=30; Color='2563EB'; LeftColor='2563EB'; RightColor='E11D48' }
    )
    foreach ($case in $cases) {
        try {
            $detail = Assert-PlayerCase $case
            $results.Add("Player $($case.Id) PASS $detail")
        } catch {
            $failed++
            $results.Add("Player $($case.Id) FAIL $($_.Exception.Message)")
        }
    }
} finally {
    Pop-Location
    $results | Set-Content -LiteralPath (Join-Path $run 'result.txt') -Encoding utf8
}

Write-Output "Canvas auto layout: $(11 - $failed) passed, $failed failed (2 Editor invocations, 9 Player cases)."
$results | Where-Object { $_ -match ' FAIL ' }
Write-Output "Evidence $run"
if ($failed) { exit 1 }
