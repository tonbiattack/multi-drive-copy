#Requires -Version 5.1
<#
.SYNOPSIS
    DriveFlow をビルドしてインストールします。
.DESCRIPTION
    cargo build --release を実行し、mdc.exe / mdcw.exe を
    %LOCALAPPDATA%\Programs\DriveFlow へ配置します。
    その後、「送る」とスタートメニューにショートカットを作成します。
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'

$root = $PSScriptRoot
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\DriveFlow'
$legacyDir = Join-Path $env:LOCALAPPDATA 'Programs\MultiDriveCopy'
$guiPath = Join-Path $installDir 'mdcw.exe'
$sendTo = Join-Path $env:APPDATA 'Microsoft\Windows\SendTo'
$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$settingsPath = Join-Path $env:APPDATA 'MultiDriveCopy\presets.json'

if (-not $SkipBuild) {
    Write-Host 'ビルドしています ...'
    Push-Location $root
    try {
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build に失敗しました (exit $LASTEXITCODE)"
        }
    }
    finally {
        Pop-Location
    }
}

$releaseDir = Join-Path $root 'target\release'
foreach ($name in @('mdc.exe', 'mdcw.exe')) {
    $source = Join-Path $releaseDir $name
    if (-not (Test-Path -LiteralPath $source)) {
        throw "$source が見つかりません。先にビルドしてください。"
    }
}

Get-Process -Name 'mdcw', 'mdc' -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300

# 2.0 系まで使っていた旧フォルダが残っていれば削除する
if (Test-Path -LiteralPath $legacyDir) {
    Remove-Item -LiteralPath $legacyDir -Recurse -Force
    Write-Host "旧バージョンのフォルダを削除しました: $legacyDir"
}

New-Item -ItemType Directory -Force -Path $installDir, $sendTo, $startMenu | Out-Null
foreach ($name in @('mdc.exe', 'mdcw.exe')) {
    Copy-Item -LiteralPath (Join-Path $releaseDir $name) -Destination $installDir -Force
}

$shell = New-Object -ComObject WScript.Shell
function New-AppShortcut {
    param([string]$Path, [string]$Arguments, [string]$Description)
    $shortcut = $shell.CreateShortcut($Path)
    $shortcut.TargetPath = $guiPath
    $shortcut.Arguments = $Arguments
    $shortcut.WorkingDirectory = $installDir
    $shortcut.Description = $Description
    $shortcut.IconLocation = "$guiPath,0"
    $shortcut.Save()
}

# 以前のバージョンが作った「送る」項目は消してから作り直す
Get-ChildItem -LiteralPath $sendTo -Filter '*.lnk' -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like 'E F G に一括コピー*' -or $_.Name -like 'ドライブに一括コピー*' } |
    Remove-Item -Force

New-AppShortcut -Path (Join-Path $sendTo 'ドライブに一括コピー.lnk') -Arguments '' `
    -Description '既定パターンでコピーし、検証してごみ箱へ移動します'
New-AppShortcut -Path (Join-Path $sendTo 'ドライブに一括コピー（設定）.lnk') -Arguments '-OpenSettings' `
    -Description 'DriveFlow の設定を開きます'

if (Test-Path -LiteralPath $settingsPath) {
    try {
        $json = [IO.File]::ReadAllText($settingsPath)
        $data = $json | ConvertFrom-Json
        foreach ($preset in @($data.presets)) {
            if (-not $preset.name) { continue }
            $linkName = 'ドライブに一括コピー - {0}.lnk' -f $preset.name
            $arguments = '-Preset "{0}"' -f $preset.name
            New-AppShortcut -Path (Join-Path $sendTo $linkName) -Arguments $arguments `
                -Description ("パターン「{0}」でコピーします" -f $preset.name)
        }
    }
    catch {
        Write-Warning "presets.json を読めなかったため、パターンごとのショートカットは作りませんでした: $($_.Exception.Message)"
    }
}

$legacyStart = Join-Path $startMenu 'Multi Drive Copy（設定）.lnk'
if (Test-Path -LiteralPath $legacyStart) { Remove-Item -LiteralPath $legacyStart -Force }

New-AppShortcut -Path (Join-Path $startMenu 'DriveFlow（設定）.lnk') -Arguments '-OpenSettings' `
    -Description 'DriveFlow の設定を開きます'

Write-Host ''
Write-Host 'インストールが完了しました。'
Write-Host "  実行ファイル: $installDir"
Write-Host '  使い方: 右クリック →「送る」→「ドライブに一括コピー」'
Write-Host '  設定:   右クリック →「送る」→「ドライブに一括コピー（設定）」'
