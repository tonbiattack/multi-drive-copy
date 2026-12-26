# Microsoft Store 提出ランブック（DriveFlow 2.9.0）

提出作業を任されたエージェント（muse / 水君）向けの手順書です。ここに書かれた値をそのまま Partner Center に入力してください。

## 0. 前提と引き継ぎ事項

| 項目 | 値 |
| --- | --- |
| Partner Center アカウント | `tonbiattack`（個人開発者として登録済み） |
| 予約済みアプリ名 | **DriveFlow**（Store ID `9MTXT2DWFQSS`） |
| パッケージ Identity | `tonbiattack.DriveFlow` / `CN=2F14A66E-02DF-43E2-93E0-5C5900B38D2E` |
| Package Family Name | `tonbiattack.DriveFlow_e28ksxe3fc9w4` |
| 提出パッケージ | `packaging/out/DriveFlow_2.9.0_x64.msix`（4,736,254 B / SHA-256 `D9ACA01B0327974EA1D8886A2E80B37E62B2BCC82A229A5DD10840218272A88F`） |
| 対応 OS | Windows 10 2004（10.0.19041）以降 / x64 |
| 価格 | 無料（アプリ内課金なし、広告なし） |
| ネットワーク | 一切なし（プライバシーポリシーに明記） |
| リポジトリ | https://github.com/tonbiattack/multi-drive-copy |

`packaging/out/layout/AppxManifest.xml` がパッケージの中身の正本です。Identity の Publisher は Partner Center のアカウントに紐づく値なので変更しないでください。

## 1. パッケージの再生成（必要なときだけ）

```powershell
cd C:\apps\multi-drive-copy
$env:Path = "C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64;$env:Path"
pwsh -NoProfile -File packaging\build-msix.ps1 -Version 2.9.0
```

- 引数なしなら `Cargo.toml` のバージョンと `target\release` を使います。ビルド済みなら `-SkipBuild` を付けます。
- スクリプトの `-Sign` は自己署名（`CN=DriveFlow`）で、Identity の Publisher と一致しないため**提出用には使わない**（Store が署名します）。
- 生成後に必ず確認する（スクリプトも検証します）:

```powershell
$m = [xml](Get-Content packaging\out\layout\AppxManifest.xml -Raw)
$m.Package.Identity.Name          # tonbiattack.DriveFlow
$m.Package.Identity.Publisher     # CN=2F14A66E-02DF-43E2-93E0-5C5900B38D2E
$m.Package.Identity.Version       # 2.9.0.0
$m.Package.Dependencies.TargetDeviceFamily.MinVersion  # 10.0.19041.0（「2.9.0.0」になっていたら不具合）
```

## 2. Partner Center への提出手順

1. https://partner.microsoft.com/dashboard → **Apps and games** → DriveFlow → **Start a submission**
2. **Packages**
   - `packaging/out/DriveFlow_2.9.0_x64.msix` をアップロード
   - x64 / Windows 10 以降として認識されることを確認
   - 署名なしで警告が出るのは想定どおり（Store が再署名）
3. **Properties**
   - Category: **Developer tools**（別案: Utilities & tools）
   - サブカテゴリ: File managers / Utilities
   - 「This app uses…」: 該当なし（ネットワーク・位置情報・カメラ等は未使用）
   - システム要件: Windows 10 2004 以降 / x64、RAM 4GB 以上を推奨
4. **Age ratings**
   - アンケート: 暴力・性的・薬物・ギャンブル・ユーザー生成コンテンツ等はすべて「なし」
   - ファイルコピーツールなので 3+ / Everyone 相当になる見込み
5. **Store listing**（`docs/store-listing.md` から転記）
   - 製品名: DriveFlow
   - 短い説明 / 説明（詳細） / 検索キーワード
   - 「このバージョンの新機能」に `docs/store-listing.md` の 2.9.0 セクションを貼る
   - スクリーンショット 4 枚（`assets/screenshots/store-01..04`）
   - Store ロゴ（300×300）: `packaging/out/layout/Assets/StoreLogo.png` を 300×300 で用意（拡大しても可）
   - プライバシーポリシー URL: `https://tonbiattack.github.io/multi-drive-copy/privacy.html`
   - サポート連絡先: `https://github.com/tonbiattack/multi-drive-copy/issues`
   - 言語: 日本語（既定）+ 英語（`en-US` の説明は `docs/store-listing.md` を英訳して流用可）
6. **Pricing and availability**
   - 無料 / すべての市場 / リリース日は即時
7. **Review and submit**
   - 事前チェック（自動検証）が通ることを確認
   - 送信。審査は通常 1〜3 営業日

### 提出時の注意

- **Identity の一致**: パッケージの Publisher が `CN=2F14A66E-…` でないと `Invalid package identity` で弾かれる。
- **MinVersion**: `10.0.19041.0` であること（`2.9.0.0` になっていたら `build-msix.ps1` の不具合）。
- **別名の重複**: `driveflow.exe` エイリアスはストア配布後、`%LOCALAPPDATA%\Microsoft\WindowsApps\` に現れる。既存の手動インストール（`%LOCALAPPDATA%\Programs\DriveFlow`）と共存するが、「送る」の項目は両方に作られるため、ストア版を入れたら**手動版の「送る」項目は削除**するよう案内する。
- WACK（`appcert.exe`）は管理者権限が必要なため、この環境では実行していない。Store 側の自動検証で代替する。

## 3. 公開後の確認（提出担当 → lead に報告）

1. Store からインストール → `driveflow.exe` で起動できる
2. ウィンドウタイトルが `DriveFlow`、設定画面フッターが `DriveFlow 2.9.0`
3. ファイルを「送る」→「ドライブに一括コピー」で実行できる
4. `%APPDATA%\MultiDriveCopy\presets.json` が従来の設定を引き継いでいる
5. アンインストールで設定・ログが残る（仕様どおり）

結果はこのリポジトリの Issue か、セッションに報告してください。

## 4. 未対応・既知の制約

- ARM64 パッケージは未提供（x64 のみ）
- コード署名証明書は未取得（Store 外配布は SmartScreen 警告が出る）
- 自動更新は Store に任せる（ポータブル版は手動更新）
- クラッシュ レポート / 利用状況の送信は行わない

## 5. 参照

- `docs/store-listing.md` — 文言の下書き
- `docs/privacy.md` / `docs/privacy.html` — プライバシーポリシー
- `docs/store-publishing.md` — パッケージングの技術メモ
- `packaging/build-msix.ps1` — パッケージ生成と検証
