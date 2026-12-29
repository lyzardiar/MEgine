#requires -Version 7.2
using namespace System.Security.Cryptography
using namespace System.Security.Cryptography.Pkcs
using namespace System.Security.Cryptography.X509Certificates

[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('SignPrograms', 'VerifyPrograms', 'SignManifest', 'VerifyManifest', 'VerifyRelease')][string]$Action,
    [Parameter(Mandatory)][string]$Directory
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = $OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$root = (Resolve-Path -LiteralPath $Directory).Path
# Use the repository certificate, never a key chosen by the downloaded files.
$certificate = [X509Certificate2]::new((Resolve-Path -LiteralPath "$PSScriptRoot/../releases/windows/MEngine-CodeSigning.cer").Path)
$pin = $certificate.GetCertHashString('SHA256')
$sha256 = '2.16.840.1.101.3.4.2.1'
if ($Action.StartsWith('Sign')) {
    $key = Get-Item -LiteralPath "Cert:\CurrentUser\My\$($certificate.Thumbprint)"
    if (!$key.HasPrivateKey -or $key.GetCertHashString('SHA256') -cne $pin -or $key.NotAfter -le (Get-Date) -or $key.NotBefore -gt (Get-Date)) {
        throw 'A matching, valid MEngine signing key is required in CurrentUser/My.'
    }
}

if ($Action -in 'SignPrograms', 'VerifyPrograms') {
    $files = 'me-hub.exe', 'me-editor.exe', 'me-cli.exe', 'me-player.exe' | ForEach-Object { (Resolve-Path -LiteralPath "$root/$_").Path }
    if ($Action -eq 'SignPrograms') {
        $sdk = (Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
        $tool = Get-ChildItem -Path "$sdk/bin/*/x64/signtool.exe" | Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
        if (!$tool) { throw 'Install the Windows SDK x64 signing tools.' }
        & $tool.FullName sign /s My /sha1 $key.Thumbprint /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 @files
        if ($LASTEXITCODE -ne 0) { throw "SignTool failed with exit code $LASTEXITCODE" }
    }
    # PowerShell maps several unrelated trust errors to UnknownError. Ask WinTrust
    # for the precise result, without installing our leaf as a system trust anchor.
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class MEngineTrust {
    [StructLayout(LayoutKind.Sequential)]
    struct Subject { public int Size; public IntPtr Path, Handle, KnownSubject; }
    [StructLayout(LayoutKind.Sequential)]
    struct TrustData {
        public int Size;
        public IntPtr Policy, Sip;
        public uint UI, Revocation, Choice;
        public IntPtr File;
        public uint StateAction;
        public IntPtr State, Url;
        public uint Flags, Context;
        public IntPtr SignatureSettings;
    }

    [DllImport("wintrust.dll", ExactSpelling = true)]
    static extern uint WinVerifyTrust(IntPtr window, ref Guid action, ref TrustData data);

    public static uint Verify(string path) {
        var action = new Guid("00AAC56B-CD44-11D0-8CC2-00C04FC295EE"); // WINTRUST_ACTION_GENERIC_VERIFY_V2
        var file = new Subject { Size = Marshal.SizeOf<Subject>(), Path = Marshal.StringToHGlobalUni(path) };
        var data = new TrustData { Size = Marshal.SizeOf<TrustData>(), UI = 2, Choice = 1, File = Marshal.AllocHGlobal(file.Size) };
        try {
            Marshal.StructureToPtr(file, data.File, false);
            return WinVerifyTrust(IntPtr.Zero, ref action, ref data);
        } finally {
            Marshal.FreeHGlobal(data.File);
            Marshal.FreeHGlobal(file.Path);
        }
    }
}
'@
    foreach ($file in $files) {
        $sig = Get-AuthenticodeSignature -LiteralPath $file
        if ($sig.SignatureType -ne 'Authenticode' -or !$sig.TimeStamperCertificate -or $sig.SignerCertificate.GetCertHashString('SHA256') -cne $pin) {
            throw "Invalid Authenticode signer or missing timestamp for $file"
        }
        # A pinned self-signed signer may have CERT_E_UNTRUSTEDROOT. Never accept a generic UnknownError.
        $status = [MEngineTrust]::Verify($file)
        if ($status -notin 0, 0x800B0109u) { throw "Authenticode verification failed for $file ($($sig.Status))" }
        Write-Output "$file signed by $pin, timestamped by $($sig.TimeStamperCertificate.Subject)"
    }
    return
}

$sums = "$root/SHA256SUMS.txt"
$signature = "$sums.p7s"
$content = [ContentInfo]::new([IO.File]::ReadAllBytes($sums))
$cms = [SignedCms]::new($content, $true)
if ($Action -eq 'SignManifest') {
    $signer = [CmsSigner]::new($key)
    $signer.IncludeOption = [X509IncludeOption]::EndCertOnly
    $signer.DigestAlgorithm = [Oid]::new($sha256)
    $cms.ComputeSignature($signer, $true)
    [IO.File]::WriteAllBytes($signature, $cms.Encode())
    return
}

$encoded = [IO.File]::ReadAllBytes($signature)
$envelope = [SignedCms]::new()
$envelope.Decode($encoded)
if ($envelope.ContentInfo.Content.Length) { throw 'Expected a detached CMS signature.' }
$cms.Decode($encoded)
if ($cms.SignerInfos.Count -ne 1 -or $cms.SignerInfos[0].DigestAlgorithm.Value -ne $sha256 -or $cms.SignerInfos[0].Certificate.GetCertHashString('SHA256') -cne $pin) {
    throw 'Unexpected checksum signer or digest algorithm.'
}
$cms.CheckSignature($true)
$entries = [Text.Encoding]::ASCII.GetString($content.Content).TrimEnd("`n").Split("`n")
$expected = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
foreach ($entry in $entries) {
    if ($entry -cnotmatch '^([0-9a-f]{64})  (release\.json|MEngine-[a-zA-Z0-9+._-]+\.zip)$') { throw "Invalid checksum entry $entry" }
    $name = $Matches[2]
    if (!$expected.Add($name)) { throw "Duplicate release file $name" }
    if ($Action -eq 'VerifyRelease' -and (Get-FileHash -LiteralPath "$root/$name" -Algorithm SHA256).Hash -ne $Matches[1]) { throw "Checksum mismatch for $name" }
    if ($name -cmatch '^MEngine-([0-9].*)\.zip$') { $keyName = $Matches[1] }
}
if (!$keyName -or !$expected.SetEquals([string[]]@("MEngine-$keyName.zip", "MEngine-Hub-$keyName.zip", "MEngine-Editor-$keyName.me-engine.zip", 'release.json'))) {
    throw 'Expected three matching MEngine archives and release.json.'
}
if ((Split-Path $root -Leaf) -cmatch '^mengine-v(.+)$' -and !$keyName.StartsWith("$($Matches[1])-win-x64-", [StringComparison]::Ordinal)) {
    throw 'Signed Windows build does not match the release tag.'
}
Write-Output "SHA256SUMS.txt verified against MEngine certificate $pin"
if ($Action -eq 'VerifyManifest') { return }
$index = Get-Content -LiteralPath "$root/release.json" -Raw -Encoding utf8 | ConvertFrom-Json
if ($index.signing.certificate_sha256 -ne $pin -or (Get-FileHash -LiteralPath "$root/MEngine-CodeSigning.cer").Hash -ne $pin) {
    throw 'Release certificate mismatch.'
}
Write-Output 'Verified three archives, release.json and the public certificate.'
