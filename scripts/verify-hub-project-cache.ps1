#Requires -Version 7.4
[CmdletBinding()]
param(
    [string]$BinDir = $(if ($env:MENGINE_BIN_DIR) { $env:MENGINE_BIN_DIR } else { 'target/release' }),
    [switch]$FixtureOnly
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'The Hub cache matrix requires Windows and NTFS.' }

$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$bin = (Resolve-Path -LiteralPath $BinDir).Path
$evidenceRoot = Join-Path $repo 'tmp/docs-artifacts/testing-batches/hub-project-cache'
$runId = [guid]::NewGuid().ToString('N')
$run = Join-Path $evidenceRoot $runId
$work = Join-Path $run 'work'
$state = Join-Path $work 'hub-state'
$pack = Join-Path $work 'engine-pack'
$decoy = Join-Path $work 'external-decoy'
$catalog = Join-Path $state 'hub_projects.ron'
$hubDir = Join-Path $work 'hub-bin'
$hub = Join-Path $hubDir 'me-hub.exe'
$homeState = Join-Path $env:USERPROFILE '.mengine'
$reparse = [IO.FileAttributes]::ReparsePoint
$directory = [IO.FileAttributes]::Directory
$readOnly = [IO.FileAttributes]::ReadOnly
$evidenceLimit = 64KB
$binaries = [ordered]@{}
$cases = [ordered]@{}
1..8 | ForEach-Object { $cases[('HC-{0:00}' -f $_)] = 'NotRun' }
1..10 | ForEach-Object { $cases[('HCU-{0:00}' -f $_)] = 'NotRun' }
$log = [Collections.Generic.List[string]]::new()
$holders = [Collections.Generic.List[Diagnostics.Process]]::new()
$utf8 = [Text.UTF8Encoding]::new($false)

function Require($Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

function Absolute([string]$Path) {
    if ($Path.StartsWith('\\?\UNC\')) { return '\\' + $Path.Substring(8) }
    if ($Path.StartsWith('\\?\')) { return $Path.Substring(4) }
    return [IO.Path]::GetFullPath($Path)
}

function NativePath([string]$Path) {
    $full = Absolute $Path
    if ($full.StartsWith('\\')) { return '\\?\UNC\' + $full.Substring(2) }
    return '\\?\' + $full
}

function Assert-PlainAncestors([string]$Path) {
    for ($item = [IO.DirectoryInfo]::new($Path); $null -ne $item; $item = $item.Parent) {
        if ($item.Exists) { Require (($item.Attributes -band $reparse) -eq 0) "Reparse ancestor: $($item.FullName)" }
    }
}

function Remove-OwnedTree([string]$Path) {
    $full = Absolute $Path
    Require ($full.StartsWith($work + '\', [StringComparison]::OrdinalIgnoreCase) -or $full -eq $work) "Cleanup outside run: $full"
    Assert-PlainAncestors ([IO.Path]::GetDirectoryName($full))
    $native = NativePath $full
    if (-not [IO.Path]::Exists($native)) { return }
    $attributes = [IO.File]::GetAttributes($native)
    if ($attributes -band $directory) {
        if (-not ($attributes -band $reparse)) {
            foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($native)) { Remove-OwnedTree $entry }
        }
        [IO.Directory]::Delete($native, $false)
        return
    }
    if (($attributes -band $readOnly) -and -not ($attributes -band $reparse)) {
        Require (-not ($full.StartsWith($pack + '\', [StringComparison]::OrdinalIgnoreCase) -or $full.StartsWith($hubDir + '\', [StringComparison]::OrdinalIgnoreCase))) "Candidate hard link became read-only: $full"
        [IO.File]::SetAttributes($native, $attributes -band (-bnot $readOnly))
    }
    [IO.File]::Delete($native)
}

function Write-Text([string]$Path, [string]$Text) {
    $native = NativePath $Path
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($native))
    [IO.File]::WriteAllText($native, $Text, $utf8)
}

function Read-Text([string]$Path) { [IO.File]::ReadAllText((NativePath $Path), $utf8) }

function Hash-File([string]$Path) {
    $stream = [IO.File]::Open((NativePath $Path), 'Open', 'Read', ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try { [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream)).ToLowerInvariant() }
    finally { $stream.Dispose() }
}

function Manifest([string]$Root, [switch]$Protected, [switch]$IncludeDirectories) {
    $native = NativePath $Root
    if (-not [IO.Path]::Exists($native)) { return }
    if ([IO.File]::GetAttributes($native) -band $reparse) { return [pscustomobject]@{ path = '.'; kind = 'link' } }
    $pending = [Collections.Generic.Stack[string]]::new()
    $pending.Push($native)
    while ($pending.Count) {
        foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($pending.Pop())) {
            $rel = $entry.Substring($native.Length + 1).Replace('\', '/')
            if ($Protected -and $rel -match '^Library/(?:Cache$|\.active-sessions$|\.project-active\.lock$|\.hub-cache-journal\.ron$|\.hub-cache-quarantine-)') { continue }
            $attrs = [IO.File]::GetAttributes($entry)
            if ($attrs -band $reparse) { [pscustomobject]@{ path = $rel; kind = 'link' }; continue }
            if ($attrs -band $directory) {
                if ($IncludeDirectories) { [pscustomobject]@{ path = $rel; kind = 'directory' } }
                $pending.Push($entry)
                continue
            }
            $metaGuid = $null
            if ($rel.EndsWith('.meta', [StringComparison]::OrdinalIgnoreCase) -and (Read-Text $entry) -match 'guid\s*[:=]\s*(?:"([a-f0-9-]{32,36})"|(\(\([\d,\s]+\)\)))') {
                $metaGuid = ($Matches[1] + $Matches[2]) -replace '\s', ''
            }
            [pscustomobject]@{ path = $rel; bytes = [IO.FileInfo]::new($entry).Length; readonly = [bool]($attrs -band $readOnly); sha256 = Hash-File $entry; guid = $metaGuid }
        }
    }
}

function Snapshot([string]$Path, [switch]$Protected, [switch]$IncludeDirectories) {
    $entries = @(Manifest $Path -Protected:$Protected -IncludeDirectories:$IncludeDirectories | Sort-Object path -CaseSensitive)
    $text = ConvertTo-Json -InputObject $entries -Compress -Depth 4
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($text)))
    return [pscustomobject]@{ count = $entries.Count; sha256 = $hash }
}

function File-Snapshot([string]$Path) { [pscustomobject]@{ count = 1; sha256 = Hash-File $Path } }

function Compare-Snapshot($Before, $After, [string]$Name) {
    $same = $Before.count -eq $After.count -and $Before.sha256 -ceq $After.sha256
    $log.Add("compare $Name entries=$($Before.count)->$($After.count) sha256=$($Before.sha256)->$($After.sha256) equal=$same")
    return $same
}

function Check-Snapshot($Before, $After, [string]$Name) {
    Require (Compare-Snapshot $Before $After $Name) "Fingerprint mismatch: $Name"
}

function Field([string]$Text, [string]$Name) {
    $match = [regex]::Match($Text, '(?:^|[\s,(])' + [regex]::Escape($Name) + '\s*:\s*("(?:[^"\\]|\\.)*"|\w+)')
    Require $match.Success "Missing report field: $Name"
    $value = $match.Groups[1].Value
    if ($value.StartsWith('"')) { return ConvertFrom-Json $value }
    return $value
}

function Check-DisplayPaths([string]$Text) {
    Require (-not ($Text.Contains('\\?\') -or $Text.Contains('\\\\?\\'))) 'Hub report leaked an extended Windows path prefix.'
}

function Run-Program([string]$Exe, [string[]]$Arguments, [switch]$Background) {
    $start = [Diagnostics.ProcessStartInfo]::new($Exe)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WorkingDirectory = $work
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    if (-not $Background) {
        $start.RedirectStandardOutput = $true
        $start.RedirectStandardError = $true
        $start.StandardOutputEncoding = $utf8
        $start.StandardErrorEncoding = $utf8
    }
    $process = [Diagnostics.Process]::Start($start)
    if ($Background) { $holders.Add($process); return $process }
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        Require ($process.WaitForExit(330000)) "Process deadline: $Exe $($Arguments -join ' ')"
        return @{ exit = $process.ExitCode; stdout = $stdout.GetAwaiter().GetResult().Trim(); stderr = $stderr.GetAwaiter().GetResult().Trim() }
    } finally {
        if (-not $process.HasExited) { $process.Kill($true); [void]$process.WaitForExit(10000) }
        $process.Dispose()
    }
}

function Hub([string[]]$Arguments, [int]$ExitCode = 0, [string]$Pattern = '') {
    $argsList = @('--state-dir', $state) + $Arguments
    $result = Run-Program $hub $argsList
    $output = $result.stdout + "`n" + $result.stderr
    $command = ConvertTo-Json -InputObject @($argsList | ForEach-Object { $_.Replace($work, '$WORK') }) -Compress
    $log.Add("me-hub exit=$($result.exit) $command")
    if ($result.exit -ne $ExitCode) { $log.Add(($output.Substring(0, [Math]::Min(1500, $output.Length)))) }
    Require ($result.exit -eq $ExitCode) "me-hub exit $($result.exit), expected $ExitCode, arguments $command"
    Check-DisplayPaths $output
    Require ($output -match $Pattern) "Hub output missing expected evidence: $Pattern"
    return $result.stdout
}

function Cache([string]$Project, [string]$Action, [string[]]$Options = @(), [int]$ExitCode = 0, [string]$Pattern = '') {
    $before = Snapshot $Project -Protected
    $outside = Snapshot $decoy
    $catalogBefore = File-Snapshot $catalog
    try { Hub (@('project', "cache-$Action", $Project) + $Options) $ExitCode $Pattern }
    finally {
        $checks = @(
            Compare-Snapshot $before (Snapshot $Project -Protected) "$Action/project"
            Compare-Snapshot $outside (Snapshot $decoy) "$Action/decoy"
            Compare-Snapshot $catalogBefore (File-Snapshot $catalog) "$Action/catalog"
        )
        Require ($false -notin $checks) "Protected project, decoy or catalog mutated: $Action at $Project"
    }
}

function New-Project([string]$Root, [string]$Template = '2d') {
    [void][IO.Directory]::CreateDirectory((NativePath ([IO.Path]::GetDirectoryName($Root))))
    [void](Hub @('project', 'new', $Root, '--template', $Template, '--name', ([IO.Path]::GetFileName($Root)), '--engine', $pack))
}

function Add-Atlas([string]$Root) {
    $atlas = Join-Path $Root 'assets/atlases/HudVerify.spriteatlas.ron'
    Write-Text $atlas '(schema_version: 1, max_page_size: 2048, padding_px: 2, entries: [Folder(path: "assets/textures")])'
    Write-Text "$atlas.meta" '(schema_version: 2, guid: ((17,17,17,17,34,34,67,51,132,68,85,85,85,85,85,1)), importer: SpriteAtlas)'
}

function Put-Fixture([string]$Path, [string]$Magic, [int]$Bytes) {
    Write-Text $Path $Magic.PadRight($Bytes, 'x')
}

function Write-Journal([string]$Project, [string]$Id, [string]$Stage, [bool]$Quarantined = $true) {
    $location = if ($Quarantined) { "Some(`"Library/.hub-cache-quarantine-$Id`")" } else { 'None' }
    Write-Text (Join-Path $Project 'Library/.hub-cache-journal.ron') "(schema_version: 1, tx_id: `"$Id`", mode: Rebuild, quarantine_dir: $location, clear_readonly: false, started_at: 1796058120450, stage: $Stage, op_log_dir: None)"
}

function Cache-Root([string]$Root) { Join-Path $Root 'Library/Cache' }

function Assert-NoResidue([string]$Root) {
    $residue = @([IO.Directory]::EnumerateFileSystemEntries((NativePath (Join-Path $Root 'Library')), '.hub-cache-*'))
    Require ($residue.Count -eq 0) "Maintenance residue at $Root"
}

function Ready([string]$Root, [string]$Checkpoint) {
    $launches = Join-Path $state 'launches'
    $prior = if ([IO.Directory]::Exists($launches)) { [IO.Directory]::GetDirectories($launches) }
    $protected = Snapshot $Root -Protected
    $history = Read-Text $catalog
    $out = Hub @('project', 'open', $Root, '--target', 'player', '--headless', '--engine', $pack) 0 'status:\s*Ready'
    $fresh = @([IO.Directory]::GetDirectories($launches) | Where-Object { $_ -notin $prior })
    Require ($fresh.Count -eq 1) "Expected one fresh launch attempt ($Checkpoint)."
    $receipt = Read-Text (Join-Path $fresh[0] 'result.ron')
    $expectedScene = Field (Read-Text (Join-Path $Root 'meproject.ron')) 'startup_scene'
    foreach ($key in 'schema_version', 'pid', 'role', 'engine_version', 'build_id', 'project', 'scene', 'status') {
        Require ((Field $receipt $key) -ceq (Field $out $key)) "Ready stdout disagrees with result.ron: $key"
    }
    Require ((Field $receipt 'schema_version') -eq '1' -and [int](Field $receipt 'pid') -gt 0 -and (Field $receipt 'role') -eq 'Player' -and (Field $receipt 'status') -eq 'Ready') 'Invalid Ready identity.'
    Require ((Field $receipt 'engine_version') -ceq $engineVersion -and (Field $receipt 'build_id') -ceq $buildId) 'Ready engine identity mismatch.'
    Require ((Absolute (Field $receipt 'project')) -ieq (Absolute $Root) -and (Field $receipt 'scene').Replace('\','/') -ceq $expectedScene.Replace('\','/')) 'Ready project or scene mismatch.'
    $stream = [IO.File]::OpenRead((Join-Path $fresh[0] 'capture.png'))
    try { $header = [byte[]]::new(24); $stream.ReadExactly($header, 0, $header.Length) } finally { $stream.Dispose() }
    Require ([Convert]::ToHexString($header) -match '^89504E470D0A1A0A0000000D4948445200000500000002D0$') 'Expected a 1280×720 PNG.'
    $afterHistory = Read-Text $catalog
    $entryPattern = '(?s)root\s*:\s*("(?:[^"\\]|\\.)*"),(?:(?!\broot\s*:).)*?last_opened_at\s*:\s*(None|Some\(\s*\d+\s*\))'
    $clock = foreach ($text in @($history, $afterHistory)) {
        $entries = @([regex]::Matches($text, $entryPattern) | Where-Object { (Absolute (ConvertFrom-Json $_.Groups[1].Value)) -ieq (Absolute $Root) })
        Require ($entries.Count -eq 1) "Expected one catalog row for $Root"
        if ($entries[0].Groups[2].Value -match '\d+') { [long]$Matches[0] } else { 0L }
    }
    Require ($clock[1] -gt $clock[0]) "Matching Ready did not advance last_opened_at ($Checkpoint)."
    Check-Snapshot $protected (Snapshot $Root -Protected) "$Checkpoint/ready"
    $log.Add("ready $Checkpoint pid=$(Field $receipt 'pid') role=Player scene=$expectedScene last_opened_at=$($clock[0])->$($clock[1])")
}

function Wait-Holder([Diagnostics.Process]$Process, [string]$Signal) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while (-not [IO.File]::Exists($Signal) -and -not $Process.HasExited -and $watch.Elapsed.TotalSeconds -lt 30) { Start-Sleep -Milliseconds 40 }
    Require ([IO.File]::Exists($Signal) -and -not $Process.HasExited) "Lock holder did not signal: $Signal"
}

function Stop-Holder([Diagnostics.Process]$Process) {
    if (-not $Process.HasExited) { $Process.Kill($true); Require ($Process.WaitForExit(10000)) 'Child failed to drain.' }
}

function Case([string]$Id, [scriptblock]$Action) {
    try { & $Action; $cases[$Id] = 'Passed' }
    catch { $cases[$Id] = 'Failed'; $log.Add("failure $Id $($_.Exception.Message)"); Write-Warning "$Id failed: $($_.Exception.Message)" }
}

function Atlas-Pages([string]$Root) {
    Manifest (Join-Path (Cache-Root $Root) 'sprite-atlas') | Where-Object { $_.path -match '\.mcook$' }
}

function Check-Atlas([string]$Root) {
    $pages = @(Atlas-Pages $Root)
    Require ($pages.Count -gt 0) "No rebuilt atlas page at $Root"
    $deepest = 0
    foreach ($page in $pages) {
        $path = Join-Path (Join-Path (Cache-Root $Root) 'sprite-atlas') $page.path
        $stream = [IO.File]::OpenRead((NativePath $path))
        try { $magic = [byte[]]::new(8); $stream.ReadExactly($magic, 0, $magic.Length) } finally { $stream.Dispose() }
        Require ([Text.Encoding]::ASCII.GetString($magic) -ceq 'MECOOK02') "Invalid MCook header: $path"
        $deepest = [Math]::Max($deepest, $path.Length)
    }
    return $deepest
}

function Set-ReadOnly([string]$Path) {
    $native = NativePath $Path
    [IO.File]::SetAttributes($native, ([IO.File]::GetAttributes($native) -bor $readOnly))
}

function Match-Fields([string]$Report, [hashtable]$Expected) {
    foreach ($key in $Expected.Keys) {
        Require ((Field $Report $key) -ceq [string]$Expected[$key]) "Report field $key mismatch, expected $($Expected[$key])"
    }
}

function Test-Ui([string]$UiDir) {
    $text = Hub @('--verify-hub-cache-ui', $UiDir)
    $reports = @(Manifest $UiDir | Where-Object { $_.path -match '\.(ron|json|txt|log)$' -and $_.bytes -le 262144 })
    $allText = @($text) + @($reports | ForEach-Object { Read-Text (Join-Path $UiDir $_.path) })
    Check-DisplayPaths ($allText -join [Environment]::NewLine)
    # The candidate must supply an explicit per-case verdict. Aggregate "passed" and capture counts alone do not qualify.
    foreach ($id in @($cases.Keys | Where-Object { $_ -like 'HCU-*' })) {
        Case $id {
            $proof = $allText | Where-Object {
                $_ -match "(?im)\b$id\b\s*[""'\]]?\s*(?:[:=|—-]\s*)?(?:pass(?:ed)?|ok|true)\b" -or
                $_ -match "(?is)[({]\s*""?(?:id|case|case_id|name)""?\s*:\s*""$id""\s*,[^{}()]{0,500}?\b(?:status|passed|ok)""?\s*:\s*""?(?:passed|true|ok)\b" -or
                $_ -match "(?is)\bcases_passed""?\s*:\s*\[[^\]]*""$id"""
            } | Select-Object -First 1
            Require (-not [string]::IsNullOrWhiteSpace($proof)) "Candidate UI output lacks an explicit $id pass verdict."
            $log.Add("ui $id explicit pass")
        }
    }
    $captures = @(Manifest $UiDir | Where-Object { $_.path -match '\.png$' -and $_.bytes -gt 24 })
    Require ($captures.Count -ge 6) "Expected at least six offscreen captures, got $($captures.Count)."
    Require (@($cases.Keys | Where-Object { $_ -like 'HCU-*' -and $cases[$_] -ne 'Passed' }).Count -eq 0) 'One or more HCU cases lack passing evidence.'
    $log.Add("ui captures=$($captures.Count)")
}

Assert-PlainAncestors $evidenceRoot
[void][IO.Directory]::CreateDirectory($work)
$failure = $null
$stage = 'setup'
$homeBefore = $null
$homeExisted = $false
try {
    $homeExisted = [IO.Path]::Exists($homeState)
    $log.Add('WORK=' + $work)
    $homeBefore = Snapshot $homeState -IncludeDirectories
    [void][IO.Directory]::CreateDirectory($pack)
    [void][IO.Directory]::CreateDirectory($hubDir)
    foreach ($name in 'me-hub.exe', 'me-cli.exe', 'me-editor.exe', 'me-player.exe') {
        $source = Join-Path $bin $name
        Require ([IO.File]::Exists($source)) "Candidate file missing: $source"
        Require (([IO.File]::GetAttributes($source) -band ($reparse -bor $readOnly)) -eq 0) "Candidate must be an ordinary writable-attribute file: $source"
        $binaries[$name] = Hash-File $source
        $link = if ($name -eq 'me-hub.exe') { $hub } else { Join-Path $pack $name }
        New-Item -ItemType HardLink -Path $link -Target $source | Out-Null
        Require ((Hash-File $link) -ceq $binaries[$name]) "Hard link fingerprint mismatch: $name"
    }
    $engine = Hub @('engine', 'describe')
    $engineVersion = Field $engine 'engine_version'
    $buildId = Field $engine 'build_id'
    if ($FixtureOnly) {
        # A pre-feature Hub can scaffold fixtures against another compatible engine installation.
        $cliIdentity = Run-Program (Join-Path $pack 'me-cli.exe') @('--engine-info')
        Require ($cliIdentity.exit -eq 0) 'Fixture-only CLI identity query failed.'
        Match-Fields $cliIdentity.stdout @{ role = 'Cli'; engine_version = $engineVersion; host_os = (Field $engine 'host_os'); host_arch = (Field $engine 'host_arch') }
        $cliBuild = Field $cliIdentity.stdout 'build_id'
        if ($cliBuild -cne $buildId) {
            $log.Add("fixture-only Hub build=$buildId engine pack build=$cliBuild")
            $engine = [regex]::Replace($engine, '(\bbuild_id\s*:\s*)"(?:[^"\\]|\\.)*"', { param($m) $m.Groups[1].Value + (ConvertTo-Json $cliBuild -Compress) })
            $buildId = $cliBuild
        }
    }
    Write-Text (Join-Path $pack 'me-engine.ron') $engine
    [void](Hub @('engine', 'add', $pack))
    foreach ($role in 'Cli', 'Editor', 'Player') {
        $name = "me-$($role.ToLowerInvariant()).exe"
        $identity = Run-Program (Join-Path $pack $name) @('--engine-info')
        $log.Add("$name --engine-info exit=$($identity.exit) $($identity.stdout)")
        Require ($identity.exit -eq 0) "Cannot query candidate identity: $name"
        Match-Fields $identity.stdout @{ role = $role; engine_version = $engineVersion; build_id = $buildId; host_os = (Field $engine 'host_os'); host_arch = (Field $engine 'host_arch') }
    }

    $projects = Join-Path $work 'fixtures'
    $standard = Join-Path $projects 'hc01-standard'
    $deepRoot = Join-Path $projects ('中文 工程目录 (第一层) ' + ('深' * 88))
    $longProject = Join-Path $deepRoot ('中文 工程目录 (第二层) ' + ('深' * 88))
    $flat = Join-Path $projects 'hc03-flat'
    $legacy = Join-Path $projects 'hc03-legacy'
    $recovery = Join-Path $projects 'hc06-recovery'
    foreach ($project in $standard, $longProject, $recovery) { New-Project $project; Add-Atlas $project }
    New-Project $flat
    [IO.Directory]::Move((Join-Path $flat 'assets/scenes'), (Join-Path $flat 'scenes'))
    [IO.Directory]::Move((Join-Path $flat 'assets/textures'), (Join-Path $flat 'Textures'))
    Remove-OwnedTree (Join-Path $flat 'assets')
    Remove-OwnedTree (Join-Path $flat 'Library')
    New-Project $legacy '3d'
    Remove-OwnedTree (Join-Path $legacy 'assets')
    Remove-OwnedTree (Join-Path $legacy 'Library')
    $legacyScene = Join-Path $legacy 'scenes/LegacyRoom.mscene'
    [void][IO.Directory]::CreateDirectory((Join-Path $legacy 'scenes'))
    [IO.File]::Copy((Join-Path $repo 'crates/me-scene/src/format/fixtures/sprite_skin_v20.bin'), $legacyScene)
    Write-Text "$legacyScene.meta" '(schema_version: 2, guid: ((51,51,51,51,68,68,69,85,134,102,119,119,119,119,119,3)), importer: Scene)'
    $legacyManifest = Join-Path $legacy 'meproject.ron'
    Write-Text $legacyManifest ((Read-Text $legacyManifest) -replace 'startup_scene\s*:\s*"[^"]+"', 'startup_scene: "scenes/LegacyRoom.mscene"')
    Set-ReadOnly $legacyScene
    Set-ReadOnly "$legacyScene.meta"
    Put-Fixture (Join-Path $standard 'Library/EditorLayouts/custom.ron') '(layout:' 120
    Put-Fixture (Join-Path $standard 'Library/third_party/dcc_note.ron') '(plugin:' 48
    Put-Fixture (Join-Path $standard 'Library/WebCache/web.dat') 'WEB' 24
    Put-Fixture (Join-Path $decoy 'decoy-secret.txt') 'DECOY' 24
    Put-Fixture (Join-Path $decoy 'nested/decoy-page-00.mcook') 'MECOOK02' 128
    $decoyFingerprint = Snapshot $decoy
    Require ($longProject.Length -ge 275 -and $longProject -match '[\u3400-\u9fff]' -and $longProject.Contains(' ')) "HC-02 invalid project path: $($longProject.Length) UTF-16 units"
    $log.Add("fixture project_utf16=$($longProject.Length) engine=$engineVersion build=$buildId")
    $stage = 'fixtures-ready'

    if ($FixtureOnly) {
        $cook = Run-Program (Join-Path $pack 'me-cli.exe') @('cook', $longProject)
        $log.Add("me-cli cook $longProject exit=$($cook.exit)")
        if ($cook.exit -ne 0) { $log.Add($cook.stderr) }
        Require ($cook.exit -eq 0) 'Fixture-only atlas cook failed.'
        $fixturePage = Check-Atlas $longProject
        Require ($fixturePage -ge 360) "Fixture-only atlas page has $fixturePage UTF-16 units."
        $log.Add("fixture-only atlas_utf16=$fixturePage")
        $probe = Join-Path $longProject ('cleanup-' + ('深' * 85))
        $ownedFile = Join-Path $probe 'readonly.bin'
        Put-Fixture $ownedFile 'MECOOK02' 128
        Set-ReadOnly $ownedFile
        Require ($ownedFile.Length -ge 360) 'Extended-path fixture probe is shorter than 360 UTF-16 units.'
        $probeLink = Join-Path $probe 'junction'
        New-Item -ItemType Junction -Path $probeLink -Target $decoy | Out-Null
        Remove-OwnedTree $probe
        Require (-not [IO.Path]::Exists((NativePath $probe))) 'Fixture cleanup probe left an output directory.'
        Check-Snapshot $decoyFingerprint (Snapshot $decoy) 'fixture-only/junction-target'
        $log.Add("fixture-only cleanup probe UTF16=$($ownedFile.Length)")
    } else {
        $stage = 'acceptance'
        Case 'HC-01' {
            [void](Cache $standard rebuild @('--engine', $pack))
            $cacheRoot = Cache-Root $standard
            Put-Fixture (Join-Path $cacheRoot 'fast_v4/m_0123456789abcdef01234567.bin') 'MEMSH004' 128
            Put-Fixture (Join-Path $cacheRoot 'fast_v4/t_fedcba9876543210fedcba98.bin') 'METEX005' 64
            Put-Fixture (Join-Path $cacheRoot 'fast_v4/h_112233445566778899aabbcc.bin') 'MEHDR005' 32
            Put-Fixture (Join-Path $cacheRoot 'misc_shard.dat') 'SHARD001' 40
            $inventory = @(Manifest $cacheRoot)
            $bytes = ($inventory | Measure-Object -Property bytes -Sum).Sum
            $atlasBytes = ($inventory | Where-Object { $_.path.StartsWith('sprite-atlas/') } | Measure-Object -Property bytes -Sum).Sum
            $report = Cache $standard inspect @() 0 'ReadyNonEmpty'
            Match-Fields $report @{ cache_root_bytes = $bytes; cache_file_count = $inventory.Count; protected_editor_layouts_bytes = 120 }
            Require ($report -match 'unmanaged_library\s*:\s*\([^()]*\bbytes:\s*72\b') 'Unmanaged Library bytes should total 72.'
            $expected = @{ CookedAssets = ($bytes - $atlasBytes - 264); SpriteAtlases = $atlasBytes; EditorFastCache = 224; OtherCacheEntries = 40 }
            Require ($atlasBytes -gt 0 -and $expected.CookedAssets -gt 0) 'Expected two populated cooked classes.'
            foreach ($kind in $expected.Keys) {
                Require ($report -match "kind:\s*$kind\s*,\s*bytes:\s*$($expected[$kind])\b") "Cache class mismatch: $kind"
            }
            [void](Cache $standard clean @() 0 'Cleaned')
            Match-Fields (Cache $standard inspect @() 0 'EmptyZero') @{ cache_root_bytes = 0; cache_file_count = 0 }
            [void](Cache $standard clean @() 0 'AlreadyEmpty')
        }

        Case 'HC-02' {
            $previousPages = @()
            for ($generation = 1; $generation -le 2; $generation++) {
                [void](Cache $longProject rebuild @('--engine', $pack))
                $length = Check-Atlas $longProject
                Require ($length -ge 360) "Deepest atlas page UTF-16 length $length is below 360."
                $currentPages = @(Atlas-Pages $longProject | ForEach-Object path)
                Require (@($previousPages | Where-Object { $_ -in $currentPages }).Count -eq 0) 'Rebuild retained an atlas page from the prior generation.'
                $previousPages = $currentPages
                $log.Add("HC-02 generation=$generation project_utf16=$($longProject.Length) deepest_atlas_utf16=$length")
                Assert-NoResidue $longProject
                Ready $longProject "HC-02/rebuild-$generation"
            }
        }

        Case 'HC-03' {
            foreach ($project in $flat, $legacy) {
                [void](Cache $project inspect @() 0 'EmptyZero')
                Require (-not [IO.Directory]::Exists((Join-Path $project 'Library'))) 'Inspect created a Library directory.'
                [void](Cache $project rebuild @('--engine', $pack))
                Require (-not [IO.Directory]::Exists((Join-Path $project 'assets'))) 'Rebuild created an assets directory in a flat project.'
                [void](Cache $project clean @() 0 'Cleaned')
            }
        }

        Case 'HC-04' {
            [void](Cache $standard rebuild @('--engine', $pack))
            $root = Cache-Root $standard
            $page = @(Atlas-Pages $standard)[0]
            $target = Join-Path (Join-Path $root 'sprite-atlas') $page.path
            $helper = Join-Path $work 'hold-cache.ps1'
            Write-Text $helper @'
param($Mode, $Project, $Target, $Signal, $Version, $Build)
$ErrorActionPreference = 'Stop'
if ($Mode -eq 'Session') {
    Add-Type @"
using System;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
public static class HubSharedFileLock {
    [StructLayout(LayoutKind.Sequential)]
    struct Overlapped { public IntPtr Internal, InternalHigh; public uint Offset, OffsetHigh; public IntPtr Event; }
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool LockFileEx(SafeFileHandle file, uint flags, uint reserved, uint low, uint high, ref Overlapped ov);
    public static FileStream Hold(string path) {
        var file = new FileStream(path, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.ReadWrite | FileShare.Delete);
        var ov = new Overlapped();
        if (LockFileEx(file.SafeFileHandle, 1, 0, uint.MaxValue, uint.MaxValue, ref ov)) return file;
        file.Dispose();
        throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    }
}
"@
    $library = Join-Path $Project 'Library'
    $sessions = Join-Path $library '.active-sessions'
    [void][IO.Directory]::CreateDirectory($sessions)
    $main = [HubSharedFileLock]::Hold((Join-Path $library '.project-active.lock'))
    $sidecar = Join-Path $sessions "$PID-a1b2c3d4.ron"
    [IO.File]::WriteAllText($sidecar, "(schema_version: 1, pid: $PID, role: Editor, mode: Shared, operation: ""EditorSession"", engine_version: ""$Version"", build_id: ""$Build"", started_at_ms: $([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()))")
    $held = [HubSharedFileLock]::Hold($sidecar)
} else {
    $held = [IO.File]::Open($Target, 'Open', 'Read', 'Read')
}
[IO.File]::WriteAllText($Signal, [string]$PID)
try { Start-Sleep -Seconds 180 } finally { $held.Dispose(); if ($Mode -eq 'Session') { $main.Dispose() } }
'@
            foreach ($mode in 'Session', 'Handle') {
                $signal = Join-Path $work "$mode.ready"
                $held = Run-Program (Join-Path $PSHOME 'pwsh.exe') @('-NoProfile', '-File', $helper, $mode, $standard, $target, $signal, $engineVersion, $buildId) -Background
                try {
                    Wait-Holder $held $signal
                    if ($mode -eq 'Session') {
                        $inspect = Cache $standard inspect @() 0 'LockedInUse'
                        Require ($inspect -match "\bpid:\s*$($held.Id)\b" -and $inspect -match '\brole:\s*Editor\b') 'Shared lock report lacks expected holder.'
                    }
                    $snapshot = Snapshot $root
                    [void](Cache $standard clean @() 5 'CacheInUse')
                    Check-Snapshot $snapshot (Snapshot $root) "$mode/clean"
                    [void](Cache $standard rebuild @('--engine', $pack) 5 'CacheInUse')
                    Check-Snapshot $snapshot (Snapshot $root) "$mode/rebuild"
                } finally { Stop-Holder $held }
                [void](Cache $standard rebuild @('--engine', $pack))
                if ($mode -eq 'Session') {
                    Require (-not [IO.File]::Exists((Join-Path $standard "Library/.active-sessions/$($held.Id)-a1b2c3d4.ron"))) 'Orphan session sidecar was not swept.'
                    $page = @(Atlas-Pages $standard)[0]
                    $target = Join-Path (Join-Path $root 'sprite-atlas') $page.path
                }
            }
            [void](Cache $standard clean @() 0 'Cleaned')
        }

        Case 'HC-05' {
            [void](Cache $standard rebuild @('--engine', $pack))
            $root = Cache-Root $standard
            $page = @(Atlas-Pages $standard)[0]
            Set-ReadOnly (Join-Path (Join-Path $root 'sprite-atlas') $page.path)
            $source = [IO.Directory]::EnumerateFiles((Join-Path $standard 'assets/textures'), '*.png') | Select-Object -First 1
            Set-ReadOnly $source
            $cacheBefore = Snapshot $root
            foreach ($action in 'clean', 'rebuild') {
                [void](Cache $standard $action @() 3 'ReadOnlyBlocked')
                Check-Snapshot $cacheBefore (Snapshot $root) "readonly/$action"
            }
            [void](Cache $standard clean @('--clear-readonly') 0 'Cleaned')
            foreach ($junction in $root, (Join-Path $root 'sprite-atlas')) {
                if ($junction -ne $root) { [void](Cache $standard rebuild @('--engine', $pack)) }
                Remove-OwnedTree $junction
                [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($junction))
                New-Item -ItemType Junction -Path $junction -Target $decoy | Out-Null
                try {
                    $cacheBefore = Snapshot $root
                    [void](Cache $standard inspect @() 0 'ReparsePointBlocked')
                    foreach ($action in 'clean', 'rebuild') {
                        [void](Cache $standard $action @() 3 'ReparsePointBlocked')
                        Check-Snapshot $cacheBefore (Snapshot $root) "junction/$action"
                    }
                } finally { Remove-OwnedTree $junction }
                Check-Snapshot $decoyFingerprint (Snapshot $decoy) 'junction/detached'
            }
        }

        Case 'HC-06' {
            [void](Cache $recovery rebuild @('--engine', $pack))
            $root = Cache-Root $recovery
            $warm = Snapshot $root
            $corrupt = Join-Path $recovery 'assets/textures/corrupt.png'
            [IO.File]::WriteAllBytes($corrupt, [byte[]]@(137,80,78,71,13,10,26,10,0,255))
            Write-Text "$corrupt.meta" '(schema_version: 2, guid: ((119,119,119,119,136,136,73,153,138,170,187,187,187,187,187,7)), importer: TextureColor)'
            [void](Cache $recovery rebuild @('--engine', $pack) 5 'RebuildFailedRestored')
            Check-Snapshot $warm (Snapshot $root) 'corrupt/rollback'
            Assert-NoResidue $recovery
            Remove-OwnedTree $corrupt
            Remove-OwnedTree "$corrupt.meta"
            [void](Cache $recovery rebuild @('--engine', $pack, '--timeout-ms', '1') 5 '(?s)(?=.*RebuildFailedRestored)(?=.*(?:time.?out|timed out|deadline))')
            Check-Snapshot $warm (Snapshot $root) 'timeout/rollback'
            Assert-NoResidue $recovery
            $id = '9f4c2e81a07b4d3e8812c6509ab34ef1'
            $quarantine = Join-Path $recovery "Library/.hub-cache-quarantine-$id"
            Write-Journal $recovery $id 'PreparingQuarantine' $false
            Match-Fields (Cache $recovery inspect) @{ can_rollback = 'false' }
            Require ([IO.File]::Exists((Join-Path $recovery 'Library/.hub-cache-journal.ron'))) 'Read-only inspect removed the stale journal.'
            # Recreate each restart shape on disk; each command below starts a new Hub process.
            [IO.Directory]::Move($root, $quarantine)
            Write-Journal $recovery $id 'Rebuilding'
            Match-Fields (Cache $recovery inspect @() 0 'QuarantineResidue') @{ can_rollback = 'true' }
            [void](Cache $recovery clean @() 3 'QuarantinePending')
            [void](Cache $recovery recover @('--action', 'rollback'))
            Check-Snapshot $warm (Snapshot $root) 'restart/rollback'
            Assert-NoResidue $recovery
            Ready $recovery 'HC-06/restart-rollback'

            [IO.Directory]::Move($root, $quarantine)
            Write-Journal $recovery $id 'CommittingPurge'
            Match-Fields (Cache $recovery inspect @() 0 'QuarantineResidue') @{ can_rollback = 'false' }
            [void](Cache $recovery recover @('--action', 'rollback') 3 'RollbackConflict')
            [void](Cache $recovery recover @('--action', 'purge'))
            Match-Fields (Cache $recovery inspect @() 0 'EmptyZero') @{ cache_file_count = 0 }
            Assert-NoResidue $recovery

            [void](Cache $recovery rebuild @('--engine', $pack))
            $warm = Snapshot $root
            Put-Fixture (Join-Path $quarantine 'orphan.bin') 'MECOOK02' 128
            Match-Fields (Cache $recovery inspect @() 0 'QuarantineResidue') @{ can_rollback = 'false' }
            [void](Cache $recovery recover @('--action', 'rollback') 3 'RollbackConflict')
            [void](Cache $recovery recover @('--action', 'purge'))
            Check-Snapshot $warm (Snapshot $root) 'restart/purge-preserves-live-cache'
            Assert-NoResidue $recovery
            Write-Journal $recovery $id 'PreparingQuarantine' $false
            [void](Cache $recovery rebuild @('--engine', $pack))
            Assert-NoResidue $recovery
            Ready $recovery 'HC-06/restart-rebuild'
        }

        Case 'HC-08' { Test-Ui (Join-Path $work 'ui-offscreen') }
        Case 'HC-07' {
            Require (@('HC-01', 'HC-02', 'HC-03', 'HC-04', 'HC-05', 'HC-06' | Where-Object { $cases[$_] -ne 'Passed' }).Count -eq 0) 'One or more HC-01..06 paths lack complete fingerprint coverage.'
            Check-Snapshot $decoyFingerprint (Snapshot $decoy) 'final/decoy'
        }
    }
} catch {
    $failure = $_.Exception.Message
    $log.Add("fatal $stage $failure")
} finally {
    foreach ($holder in $holders) {
        try { Stop-Holder $holder } catch { $failure = $_.Exception.Message; $log.Add("cleanup $failure") }
        finally { $holder.Dispose() }
    }
    try {
        if ($null -ne $homeBefore) {
            Require ($homeExisted -eq [IO.Path]::Exists($homeState)) 'Host .mengine existence changed.'
            Check-Snapshot $homeBefore (Snapshot $homeState -IncludeDirectories) 'host/.mengine'
        }
        foreach ($name in $binaries.Keys) {
            $before = [pscustomobject]@{ count = 1; sha256 = $binaries[$name] }
            Check-Snapshot $before (File-Snapshot (Join-Path $bin $name)) "candidate/$name"
        }
    } catch {
        $failure = $_.Exception.Message
        $log.Add("integrity $failure")
        if (-not $FixtureOnly) { $cases['HC-07'] = 'Failed' }
    }
    try {
        Remove-OwnedTree $work
        Require (-not [IO.Path]::Exists((NativePath $work))) 'Isolated work tree remains after cleanup.'
        $log.Add('cleanup isolated work tree removed')
    } catch { $failure = $_.Exception.Message; $log.Add("cleanup $failure") }
    $logText = ($log -join "`n") + [Environment]::NewLine
    $logBytes = $utf8.GetByteCount($logText)
    if ($logBytes -ge $evidenceLimit) {
        $failure = "Evidence log reached the 64 KB limit ($logBytes bytes)."
        $logText = $failure + [Environment]::NewLine
    }
    $status = if ($failure -or @($cases.Values | Where-Object { $_ -eq 'Failed' }).Count) { 'Failed' }
              elseif ($FixtureOnly) { 'FixtureOnly' }
              elseif (@($cases.Values | Where-Object { $_ -ne 'Passed' }).Count) { 'Failed' }
              else { 'Passed' }
    $candidateRows = @($binaries.Keys | ForEach-Object { '(file: ' + (ConvertTo-Json $_ -Compress) + ', sha256: "' + $binaries[$_] + '")' })
    $caseRows = @($cases.Keys | ForEach-Object { '(id: "' + $_ + '", status: ' + $cases[$_] + ')' })
    $failureRon = if ($failure) { 'Some(' + (ConvertTo-Json $failure -Compress) + ')' } else { 'None' }
    $receipt = "(schema_version: 1, run_id: ""$runId"", status: $status, stage: ""$stage"", candidate_dir: $(ConvertTo-Json $bin -Compress), binaries: [$($candidateRows -join ', ')], cases: [$($caseRows -join ', ')], failure: $failureRon)"
    $receiptBytes = $utf8.GetByteCount($receipt)
    if ($receiptBytes -ge $evidenceLimit) {
        $status = 'Failed'
        $failure = "Evidence receipt reached the 64 KB limit ($receiptBytes bytes)."
        $receipt = "(schema_version: 1, run_id: `"$runId`", status: Failed, stage: `"$stage`", candidate_dir: `"`", binaries: [$($candidateRows -join ', ')], cases: [$($caseRows -join ', ')], failure: Some(`"$failure`"))"
    }
    Write-Text (Join-Path $run 'hub-cache-verify.log') $logText
    Write-Text (Join-Path $run 'receipt.ron') $receipt
}

Write-Host "Hub cache: $status. Receipt: $(Join-Path $run 'receipt.ron')"
if ($status -eq 'Failed') { exit 1 }
