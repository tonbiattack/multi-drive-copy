#Requires -Version 5.1
<#
.SYNOPSIS
    DriveFlow をアンインストールします。
.DESCRIPTION
    実行ファイル、スタートメニュー、「送る」のショートカットを削除します。
    設定ファイル (%APPDATA%\MultiDriveCopy\presets.json) は残します。
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

$installDir = Join-Path $env:LOCALAPPDATA 'Programs\DriveFlow'
$legacyDir = Join-Path $env:LOCALAPPDATA 'Programs\MultiDriveCopy'
$sendTo = Join-Path $env:APPDATA 'Microsoft\Windows\SendTo'
$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'

Get-Process -Name 'mdcw', 'mdc' -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300

if (Test-Path -LiteralPath $installDir) {
    Remove-Item -LiteralPath $installDir -Recurse -Force
    Write-Host "削除しました: $installDir"
}

# 旧バージョンのフォルダが残っていれば削除する
if (Test-Path -LiteralPath $legacyDir) {
    Remove-Item -LiteralPath $legacyDir -Recurse -Force
    Write-Host "削除しました: $legacyDir"
}

$startLink = Join-Path $startMenu 'DriveFlow（設定）.lnk'
if (Test-Path -LiteralPath $startLink) {
    Remove-Item -LiteralPath $startLink -Force
    Write-Host "削除しました: $startLink"
}

Get-ChildItem -LiteralPath $sendTo -Filter '*.lnk' -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like 'E F G に一括コピー*' -or $_.Name -like 'ドライブに一括コピー*' } |
    ForEach-Object {
        Remove-Item -LiteralPath $_.FullName -Force
        Write-Host "削除しました: $($_.FullName)"
    }

Write-Host ''
Write-Host 'アンインストールが完了しました。'
Write-Host '設定 (%APPDATA%\MultiDriveCopy) は残しています。不要なら手動で削除してください。'
