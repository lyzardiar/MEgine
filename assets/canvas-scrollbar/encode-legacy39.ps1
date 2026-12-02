param(
    [string]$FixtureDirectory = (Join-Path $PSScriptRoot 'assets/scenes')
)

$ErrorActionPreference = 'Stop'
$baseline = '8bd5bfafc1beea0fc600f1125ea9a107eb58d207'
$current = git rev-parse HEAD
if ($LASTEXITCODE -ne 0 -or $current -ne $baseline) {
    throw "Run the encoder from a managed MEgine checkout at $baseline."
}
git diff --quiet HEAD -- crates Cargo.toml Cargo.lock
if ($LASTEXITCODE -ne 0) {
    throw 'The baseline crate sources or Cargo manifests differ from HEAD.'
}

$directory = (Resolve-Path -LiteralPath $FixtureDirectory).Path
$inputScene = Join-Path $directory 'Legacy39.mscene.ron'
$outputScene = Join-Path $directory 'Legacy39.mscene.bin'
if (!(Test-Path -LiteralPath $inputScene -PathType Leaf)) {
    throw "Legacy RON source is missing at $inputScene."
}
$testSource = Join-Path (Get-Location) 'crates/me-scene/tests/canvas_scrollbar_baseline_encode.rs'
if (Test-Path -LiteralPath $testSource) {
    throw "An encoder test already exists at $testSource."
}
$test = @"
#[test]
fn encode_legacy_scrollbar_fixture() {
    let source = std::path::Path::new(env!("ME_SCROLLBAR_LEGACY_RON"));
    let output = std::path::Path::new(env!("ME_SCROLLBAR_LEGACY_BIN"));
    let scene = me_scene::load_scene_ron(source).unwrap();
    assert_eq!(scene.schema_version, 39);
    me_scene::save_scene_bin(output, &scene).unwrap();
    assert_eq!(&std::fs::read(output).unwrap()[..8], b"MSCENE39");
}
"@

$previousSource = $env:ME_SCROLLBAR_LEGACY_RON
$previousOutput = $env:ME_SCROLLBAR_LEGACY_BIN
[IO.File]::WriteAllText($testSource, $test)
try {
    $env:ME_SCROLLBAR_LEGACY_RON = $inputScene
    $env:ME_SCROLLBAR_LEGACY_BIN = $outputScene
    cargo test -q -p me-scene --test canvas_scrollbar_baseline_encode
    if ($LASTEXITCODE -ne 0) {
        throw "Baseline encoder exited with code $LASTEXITCODE."
    }
} finally {
    $env:ME_SCROLLBAR_LEGACY_RON = $previousSource
    $env:ME_SCROLLBAR_LEGACY_BIN = $previousOutput
    Remove-Item -LiteralPath $testSource
}

$sidecar = "$outputScene.meta"
if (!(Test-Path -LiteralPath $sidecar)) {
    [IO.File]::WriteAllText($sidecar, @"
(
    schema_version: 2,
    guid: ((250, 238, 153, 224, 51, 167, 74, 117, 128, 9, 148, 143, 154, 105, 82, 81)),
    importer: Scene,
)
"@ + [Environment]::NewLine)
}
Get-FileHash -LiteralPath $outputScene -Algorithm SHA256
