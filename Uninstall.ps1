$sendTo = [Environment]::GetFolderPath('SendTo')
$shortcut = Join-Path $sendTo 'E F G に一括コピー.lnk'
if (Test-Path -LiteralPath $shortcut) { Remove-Item -LiteralPath $shortcut -Force }
$settingsShortcut = Join-Path $sendTo 'E F G に一括コピー（設定）.lnk'
if (Test-Path -LiteralPath $settingsShortcut) { Remove-Item -LiteralPath $settingsShortcut -Force }
Get-ChildItem -LiteralPath $sendTo -Filter 'E F G に一括コピー - *.lnk' -ErrorAction SilentlyContinue |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
Get-ChildItem -LiteralPath $sendTo -Filter 'E F G に一括コピー（検証してごみ箱へ） - *.lnk' -ErrorAction SilentlyContinue |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\MultiDriveCopy'
if (Test-Path -LiteralPath $installDir) { Remove-Item -LiteralPath $installDir -Recurse -Force }
Write-Host 'アンインストールしました。プリセットは %APPDATA%\MultiDriveCopy に残しています。'
