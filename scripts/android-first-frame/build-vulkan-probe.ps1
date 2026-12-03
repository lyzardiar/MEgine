param(
    [Parameter(Mandatory)][string]$Production,
    [Parameter(Mandatory)][string]$Ndk,
    [Parameter(Mandatory)][string]$Out,
    [string]$KeyStore = "$env:USERPROFILE/.android/debug.keystore"
)

$ErrorActionPreference = 'Stop'
$receipt = Get-Content -LiteralPath $Production -Raw | ConvertFrom-Json
$env:JAVA_HOME = $receipt.environment.JAVA_HOME
$sdk = $receipt.environment.ANDROID_HOME
$bin = Join-Path $sdk 'build-tools/36.1.0'
$platform = Join-Path $sdk 'platforms/android-36/android.jar'
$llvm = Join-Path $Ndk 'toolchains/llvm/prebuilt/windows-x86_64/bin'
$outDir = (New-Item -ItemType Directory -Path $Out).FullName
New-Item -ItemType Directory -Path "$outDir/classes" | Out-Null

function Invoke-Checked([string]$Executable, [string[]]$Arguments) {
    & $Executable @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Executable exited $LASTEXITCODE" }
}

Invoke-Checked "$env:JAVA_HOME/bin/javac.exe" @('--release', '8', '-cp', $platform, '-d', "$outDir/classes", "$PSScriptRoot/VulkanProbeActivity.java")
Invoke-Checked "$env:JAVA_HOME/bin/jar.exe" @('cf', "$outDir/classes.jar", '-C', "$outDir/classes", '.')
Invoke-Checked "$bin/d8.bat" @('--min-api', '26', '--output', $outDir, "$outDir/classes.jar")
Invoke-Checked "$bin/aapt2.exe" @('link', '-I', $platform, '--manifest', "$PSScriptRoot/VulkanManifest.xml", '-o', "$outDir/unsigned.apk")

$native = foreach ($abi in @('x86_64', 'arm64-v8a')) {
    $triple = if ($abi -eq 'x86_64') { 'x86_64-linux-android26' } else { 'aarch64-linux-android26' }
    New-Item -ItemType Directory -Path "$outDir/lib/$abi" -Force | Out-Null
    Invoke-Checked "$llvm/clang.exe" @("--target=$triple", '-std=c11', '-Wall', '-Wextra', '-Werror', '-shared',
        '-Wl,-z,max-page-size=16384', "$PSScriptRoot/vulkan-probe.c", '-lvulkan', '-landroid', '-llog', '-o', "$outDir/lib/$abi/libvk_probe.so")
    "lib/$abi/libvk_probe.so"
}
Push-Location -LiteralPath $outDir
try { Invoke-Checked "$bin/aapt.exe" (@('add', 'unsigned.apk', 'classes.dex') + $native) }
finally { Pop-Location }
Invoke-Checked "$bin/zipalign.exe" @('-P', '16', '4', "$outDir/unsigned.apk", "$outDir/aligned.apk")
Invoke-Checked "$bin/apksigner.bat" @('sign', '--ks', $KeyStore, '--ks-pass', 'pass:android', '--out', "$outDir/vulkan-probe.apk", "$outDir/aligned.apk")
Invoke-Checked "$bin/apksigner.bat" @('verify', "$outDir/vulkan-probe.apk")
