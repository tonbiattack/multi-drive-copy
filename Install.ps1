$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
$source = Join-Path $PSScriptRoot 'MultiDriveCopy.ps1'
if (!(Test-Path -LiteralPath $source)) { throw 'MultiDriveCopy.ps1 が見つかりません。' }
$coreSource = Join-Path $PSScriptRoot 'MultiDriveCopy.Core.ps1'
if (!(Test-Path -LiteralPath $coreSource)) { throw 'MultiDriveCopy.Core.ps1 が見つかりません。' }
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\MultiDriveCopy'
New-Item -ItemType Directory -Path $installDir -Force | Out-Null
$target = Join-Path $installDir 'MultiDriveCopy.ps1'
Copy-Item -LiteralPath $source -Destination $target -Force
Copy-Item -LiteralPath $coreSource -Destination (Join-Path $installDir 'MultiDriveCopy.Core.ps1') -Force
. (Join-Path $PSScriptRoot 'MultiDriveCopy.Core.ps1')
# The main entries: one-click run of the default preset, and the settings form.
Sync-MainSendToShortcuts -TargetScript $target
$settingsPath = Join-Path $env:APPDATA 'MultiDriveCopy\presets.json'
$presets = @()
if (Test-Path -LiteralPath $settingsPath) {
    try {
        $saved = Get-PresetSettings $settingsPath
        $presets = @($saved.presets)
    } catch { $presets = @() }
}
Sync-PresetSendToShortcuts -TargetScript $target -Presets $presets
[System.Windows.Forms.MessageBox]::Show("インストールしました。複数選択 → 右クリック → 送る から、「E F G に一括コピー」で既定パターンを1回で実行できます。設定は「E F G に一括コピー（設定）」から開けます。", 'Multi Drive Copy', 'OK', 'Information') | Out-Null
