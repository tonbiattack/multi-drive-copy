# MSIX パッケージ

`packaging/` は DriveFlow を Microsoft Store に提出するための MSIX 一式です。

| ファイル | 内容 |
| --- | --- |
| `AppxManifest.xml` | パッケージマニフェスト。Identity・実行エイリアス `driveflow.exe`・`runFullTrust` |
| `assets/` | Store ロゴ一式（50〜310px、Wide、Splash） |
| `make-assets.ps1` | ロゴ PNG を生成するスクリプト（System.Drawing） |
| `build-msix.ps1` | レイアウト作成 → バージョン埋め込み → `makeappx` → 署名 |
| `out/` | 生成物（レイアウトと `.msix`）。`gitignore` 済み |

## ビルド

```powershell
# ビルド済みバイナリを使う
.\packaging\build-msix.ps1 -SkipBuild

# cargo build --release から実行
.\packaging\build-msix.ps1

# 自己署名して .msix を作る（テスト用）
.\packaging\build-msix.ps1 -SkipBuild -Sign
```

生成物:

- `packaging/out/layout/` — マニフェストから直接登録できるレイアウト
- `packaging/out/DriveFlow_<version>_x64.msix` — 提出・配布用

## ローカルで試す

開発者モードが有効なら、署名なしのレイアウトを登録できます。

```powershell
Add-AppxPackage -Register .\packaging\out\layout\AppxManifest.xml
Start-Process "$env:LOCALAPPDATA\Microsoft\WindowsApps\driveflow.exe" -ArgumentList '-OpenSettings'
Get-AppxPackage DriveFlow | Remove-AppxPackage   # 後片付け
```

署名済み `.msix` をインストールする場合は、`-Sign` で作った自己署名証明書を
「信頼されたルート証明機関」と「信頼された発行元」に入れる必要があります
（`CurrentUser\Root` へのインポートは UI 確認が必要なため、CI では行いません）。

## Store 提出時の注意

- `AppxManifest.xml` の `Identity Name` / `Publisher` は予約済みの実値（`tonbiattack.DriveFlow` / `CN=2F14A66E-02DF-43E2-93E0-5C5900B38D2E`）です。Partner Center 側の値と一致させてください
- 提出する `.msix` は Store が署名し直します。手元で署名する必要はありません
- `runFullTrust` を宣言しています（「送る」とファイル操作のため）
- バージョンは `Cargo.toml` の `version` から自動で 4 桁に変換されます
  （`2.9.0` → `2.9.0.0`）。Store へ出すたびに上げてください

提出の流れは [`../docs/store-submission.md`](../docs/store-submission.md)（更新提出）、
初回の公開準備は [`../docs/store-publishing.md`](../docs/store-publishing.md) を参照してください。
