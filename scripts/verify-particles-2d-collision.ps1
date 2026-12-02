param(
    [Parameter(Mandatory=$true)][string]$Editor,
    [Parameter(Mandatory=$true)][string]$Player,
    [Parameter(Mandatory=$true)][string]$Output,
    [Parameter(Mandatory=$true)][string]$LegacyEditorFrames,
    [Parameter(Mandatory=$true)][string]$LegacyPlayerFrames
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$Editor = (Resolve-Path -LiteralPath $Editor).ProviderPath
$Player = (Resolve-Path -LiteralPath $Player).ProviderPath
$LegacyEditorFrames = (Resolve-Path -LiteralPath $LegacyEditorFrames).ProviderPath
$LegacyPlayerFrames = (Resolve-Path -LiteralPath $LegacyPlayerFrames).ProviderPath
$Output = [IO.Path]::GetFullPath($Output)
$artifactRoot = [IO.Path]::GetFullPath('tmp/docs-artifacts') + [IO.Path]::DirectorySeparatorChar
if (-not $Output.StartsWith($artifactRoot, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Output must be under tmp/docs-artifacts'
}
if (Test-Path -LiteralPath $Output) { throw "Output already exists: $Output" }
$null = New-Item -ItemType Directory -Path $Output
$editorRun = Join-Path $Output 'editor'
$playerRun = Join-Path $Output 'player'
$null = New-Item -ItemType Directory -Path $playerRun
Get-FileHash -Algorithm SHA256 -LiteralPath @($Editor, $Player) |
    ConvertTo-Json | Set-Content -Encoding utf8 (Join-Path $Output 'hashes.json')

function Invoke-Checked([string]$Exe, [string[]]$Arguments, [string]$Log) {
    @{
        exe = $Exe
        arguments = $Arguments
    } | ConvertTo-Json -Compress -Depth 4 | Add-Content -Encoding utf8 (Join-Path $Output 'commands.jsonl')
    & $Exe @Arguments *> $Log
    $rc = $LASTEXITCODE
    "$rc" | Set-Content -Encoding ascii "$Log.exit"
    if ($rc -ne 0) { throw "$Exe exited $rc. See $Log" }
}

Invoke-Checked $Editor @('--nographics', '--verify-particles-2d-collision', $editorRun) (Join-Path $Output 'editor.log')
$project = Join-Path $editorRun 'project'
$pack = 'assets/particles-2d-collision/scenes'
$cases = [ordered]@{
    SweepAndFilter = "$pack/SweepAndFilter.mscene.ron"
    TieAndCorner = "$pack/TieAndCorner.mscene.ron"
    BudgetAndRegression = "$pack/BudgetAndRegression.mscene.ron"
    BudgetAndRegressionT5b = "$pack/BudgetAndRegressionT5b.mscene.ron"
    LegacyMain = 'assets/particles-2d/scenes/Main.mscene.ron'
}
foreach ($case in $cases.Keys) {
    $frames = if ($case -eq 'LegacyMain') { @(0,1,2,3,4,5,6,10) } else { @(0,1,2,3,4,5) }
    foreach ($repeat in 1..2) {
        foreach ($frame in $frames) {
            $stem = Join-Path $playerRun "$case-r$repeat-f$frame"
            $arguments = @('--project', $project, '--scene', $cases[$case], '--width', '320', '--height', '180',
                '--frames', "$frame", '--headless-capture', "$stem.png")
            if ($frame -eq $frames[-1]) {
                $arguments += @('--particle-2d-collision-report', (Join-Path $playerRun "$case-r$repeat.json"))
            }
            Invoke-Checked $Player $arguments "$stem.log"
        }
    }
}
Invoke-Checked 'python' @('assets/particles-2d-collision/verify.py', $editorRun, $playerRun,
    '--legacy-editor', $LegacyEditorFrames, '--legacy-player', $LegacyPlayerFrames) (Join-Path $Output 'comparison.log')
Get-Content -LiteralPath (Join-Path $Output 'comparison.log')
