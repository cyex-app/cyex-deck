<#
V118-58 Puts the four Visual C++ runtime files that the captions' libraries need (sherpa-onnx, ONNX
Runtime) into <Out>\vc-runtime, where app/installer/installer.nsi packs them from. They come from the
installed Visual Studio's or Build Tools' own redist folder, the highest version there. Microsoft's list:
https://learn.microsoft.com/visualstudio/releases/2026/redistribution.
  powershell -File app/installer/vc-runtime.ps1 -Out <target>\release [-From <redist MSVC folder>...]
#>
param([Parameter(Mandatory)][string]$Out, [string[]]$From)
$ErrorActionPreference = 'Stop'
$names = 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll', 'msvcp140_1.dll'
if (-not $From) {
  $From = @("${env:ProgramFiles}", "${env:ProgramFiles(x86)}" | ForEach-Object { "$_\Microsoft Visual Studio\*\*\VC\Redist\MSVC" })
  # V118-91 Installed in another place, or on another drive: Visual Studio's own list knows where.
  $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
  if (Test-Path $vswhere) { $From += @(& $vswhere -all -products '*' -property installationPath | Where-Object { $_ } | ForEach-Object { "$_\VC\Redist\MSVC" }) }
}
# <version>\x64\Microsoft.VC143.CRT; never debug_nonredist, which may not be handed out.
$dir = Get-ChildItem ($From | ForEach-Object { "$_\*\x64\Microsoft.VC14*.CRT" }) -Directory -ErrorAction SilentlyContinue |
  Where-Object { $_.Parent.Parent.Name -match '^\d+(\.\d+)+$' } |
  Sort-Object { [version]$_.Parent.Parent.Name } | Select-Object -Last 1
if (-not $dir) { throw 'No Visual C++ redist folder (VC\Redist\MSVC\<version>\x64\Microsoft.VC14x.CRT). Install the C++ build tools.' }
foreach ($n in $names) {
  $f = Join-Path $dir.FullName $n
  if (-not (Test-Path $f)) { throw "No $n in $($dir.FullName)." }
  $sig = Get-AuthenticodeSignature $f
  if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch '(^|, )O=Microsoft Corporation(,|$)') { throw "${n}: not signed by Microsoft ($($sig.Status))." }
  $b = [IO.File]::ReadAllBytes($f)
  if ([BitConverter]::ToUInt16($b, [BitConverter]::ToInt32($b, 0x3c) + 4) -ne 0x8664) { throw "$n isn't x64." }
}
$to = Join-Path $Out 'vc-runtime'
if (Test-Path $to) { Remove-Item $to -Recurse -Force }
New-Item -ItemType Directory -Force $to | Out-Null
foreach ($n in $names) { Copy-Item (Join-Path $dir.FullName $n) $to }
"Visual C++ runtime $((Get-Item (Join-Path $to $names[0])).VersionInfo.FileVersion) from $($dir.FullName)"
