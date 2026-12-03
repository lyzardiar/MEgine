param(
    [Parameter(Mandatory)][string]$Production,
    [string]$Out = 'tmp/docs-artifacts/android-first-frame/egl-probe',
    [string]$KeyStore = "$env:USERPROFILE/.android/debug.keystore"
)

$ErrorActionPreference = 'Stop'
$receipt = Get-Content -LiteralPath $Production -Raw | ConvertFrom-Json
$env:JAVA_HOME = $receipt.environment.JAVA_HOME
$bin = Join-Path $receipt.environment.ANDROID_HOME 'build-tools/36.1.0'
$platform = Join-Path $receipt.environment.ANDROID_HOME 'platforms/android-36/android.jar'
$outDir = (New-Item -ItemType Directory -Path $Out).FullName
New-Item -ItemType Directory -Path "$outDir/classes" | Out-Null

function Invoke-Checked([string]$Executable, [string[]]$Arguments) {
    & $Executable @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Executable exited $LASTEXITCODE" }
}

Invoke-Checked "$env:JAVA_HOME/bin/javac.exe" @('--release', '8', '-cp', $platform, '-d', "$outDir/classes", "$PSScriptRoot/EglProbeActivity.java")
Invoke-Checked "$env:JAVA_HOME/bin/jar.exe" @('cf', "$outDir/classes.jar", '-C', "$outDir/classes", '.')
Invoke-Checked "$bin/d8.bat" @('--min-api', '24', '--output', $outDir, "$outDir/classes.jar")
Invoke-Checked "$bin/aapt2.exe" @('link', '-I', $platform, '--manifest', "$PSScriptRoot/AndroidManifest.xml", '-o', "$outDir/unsigned.apk")
Push-Location -LiteralPath $outDir
try { Invoke-Checked "$bin/aapt.exe" @('add', 'unsigned.apk', 'classes.dex') }
finally { Pop-Location }
Invoke-Checked "$bin/zipalign.exe" @('4', "$outDir/unsigned.apk", "$outDir/aligned.apk")
Invoke-Checked "$bin/apksigner.bat" @('sign', '--ks', $KeyStore, '--ks-pass', 'pass:android', '--out', "$outDir/egl-probe.apk", "$outDir/aligned.apk")
Invoke-Checked "$bin/apksigner.bat" @('verify', "$outDir/egl-probe.apk")
