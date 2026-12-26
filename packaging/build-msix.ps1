# Builds the DriveFlow MSIX package from the release binaries.
#
#   pwsh -File packaging\build-msix.ps1             # build + pack (unsigned)
#   pwsh -File packaging\build-msix.ps1 -Sign       # + self-signed dev signature
#   pwsh -File packaging\build-msix.ps1 -SkipBuild  # reuse target\release
#
# Output: packaging\out\DriveFlow_<version>_x64.msix and packaging\out\layout
param(
    [switch]$SkipBuild,
    [switch]$Sign,
    [string]$Version,
    # Partner Center reserves the identity. Pass these when they differ from
    # packaging\AppxManifest.xml.
    [string]$IdentityName,
    [string]$Publisher,
    [string]$PublisherDisplayName,
    [string]$OutputDir = (Join-Path $PSScriptRoot 'out')
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$layout = Join-Path $OutputDir 'layout'

if (-not $Version) {
    $cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
    $match = [regex]::Match($cargo, '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"')
    if (-not $match.Success) { throw 'Cargo.toml の version を読み取れませんでした。' }
    $Version = $match.Groups[1].Value
}
# MSIX identity versions always have four numeric parts.
$parts = @($Version.Split('.'))
while ($parts.Count -lt 4) { $parts += '0' }
$msixVersion = ($parts[0..3] -join '.')

# A running copy locks target\release\mdcw.exe; stop only those two binaries.
foreach ($name in 'mdcw', 'mdc') {
    Get-Process -Name $name -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path -like '*multi-drive-copy*' } |
        Stop-Process -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 500

if (-not $SkipBuild) {
    Push-Location $root
    try {
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
if (Test-Path $layout) { Remove-Item $layout -Recurse -Force }
New-Item -ItemType Directory -Force -Path $layout | Out-Null

$release = Join-Path $root 'target\release'
foreach ($file in 'mdcw.exe', 'mdc.exe') {
    $source = Join-Path $release $file
    if (-not (Test-Path $source)) { throw "release binary missing: $source" }
    Copy-Item $source (Join-Path $layout $file)
}

$assets = Join-Path $layout 'Assets'
New-Item -ItemType Directory -Force -Path $assets | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'assets\*.png') $assets

# Stamp the identity version into the staged manifest. Only the <Identity>
# element changes: TargetDeviceFamily MinVersion must stay an OS version
# such as 10.0.19041.0, or Partner Center rejects the package.
$manifestText = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'AppxManifest.xml'))
$manifestText = [regex]::Replace(
    $manifestText,
    '(?s)(<Identity[^>]*?Version=")[0-9.]+(")',
    "`${1}$msixVersion`${2}"
)
if ($IdentityName) {
    $manifestText = [regex]::Replace($manifestText, '(?s)(<Identity[^>]*?Name=")[^"]+(")', "`${1}$IdentityName`${2}")
}
if ($Publisher) {
    $manifestText = [regex]::Replace($manifestText, '(?s)(<Identity[^>]*?Publisher=")[^"]+(")', "`${1}$Publisher`${2}")
}
if ($PublisherDisplayName) {
    $manifestText = [regex]::Replace($manifestText, '(<PublisherDisplayName>)[^<]+(</PublisherDisplayName>)', "`${1}$PublisherDisplayName`${2}")
}
[IO.File]::WriteAllText(
    (Join-Path $layout 'AppxManifest.xml'),
    $manifestText,
    (New-Object System.Text.UTF8Encoding($false))
)

$makeappx = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Directory -ErrorAction SilentlyContinue |
    Sort-Object Name -Descending |
    ForEach-Object { Join-Path $_.FullName 'x64\makeappx.exe' } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
if (-not $makeappx) { throw 'makeappx.exe が見つかりません（Windows SDK を入れてください）。' }

$msix = Join-Path $OutputDir "DriveFlow_${Version}_x64.msix"
if (Test-Path $msix) { Remove-Item $msix -Force }
& $makeappx pack /d $layout /p $msix /o
if ($LASTEXITCODE -ne 0) { throw "makeappx failed ($LASTEXITCODE)" }
Write-Host "packed: $msix"

# Sanity check the packed manifest before it reaches Partner Center.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($msix)
try {
    $entry = $zip.Entries | Where-Object { $_.FullName -eq 'AppxManifest.xml' }
    $reader = New-Object IO.StreamReader($entry.Open())
    $packed = $reader.ReadToEnd()
    $reader.Close()
} finally {
    $zip.Dispose()
}
$packedXml = [xml]$packed
$family = @($packedXml.Package.Dependencies.TargetDeviceFamily)[0]
if ($family.MinVersion -notmatch '^10\.') {
    throw "TargetDeviceFamily MinVersion が OS バージョンではありません: $($family.MinVersion)"
}
Write-Host "identity: name=$($packedXml.Package.Identity.Name) version=$($packedXml.Package.Identity.Version) publisher=$($packedXml.Package.Identity.Publisher)"
Write-Host "target: $($family.MinVersion) - $($family.MaxVersionTested)"

if ($Sign) {
    $signtool = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        ForEach-Object { Join-Path $_.FullName 'x64\signtool.exe' } |
        Where-Object { Test-Path $_ } |
        Select-Object -First 1
    if (-not $signtool) { throw 'signtool.exe が見つかりません。' }

    $subject = 'CN=DriveFlow'
    $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $subject } | Select-Object -First 1
    if (-not $cert) {
        $cert = New-SelfSignedCertificate `
            -Type Custom `
            -Subject $subject `
            -KeyUsage DigitalSignature `
            -FriendlyName 'DriveFlow development' `
            -CertStoreLocation 'Cert:\CurrentUser\My' `
            -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    }
    $pfx = Join-Path $OutputDir 'DriveFlow-dev.pfx'
    $password = ConvertTo-SecureString -String 'driveflow' -AsPlainText -Force
    Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $password | Out-Null
    $cer = Join-Path $OutputDir 'DriveFlow-dev.cer'
    Export-Certificate -Cert $cert -FilePath $cer | Out-Null
    Import-Certificate -FilePath $cer -CertStoreLocation 'Cert:\CurrentUser\TrustedPeople' | Out-Null

    & $signtool sign /fd SHA256 /f $pfx /p driveflow /a $msix
    if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
    Write-Host "signed: $msix"
}

Write-Host "layout: $layout"
Write-Host "install (developer mode): Add-AppxPackage -Register '$layout\AppxManifest.xml'"
