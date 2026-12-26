# Microsoft Store への提出手順

DriveFlow を Microsoft Store で公開するための手順です。
コード側の準備（ドライブ選択の汎用化・表示名・MSIX）は済んでいる前提で、
Partner Center 側の作業をまとめます。

## 1. 開発者アカウント

- 個人開発者の登録は 2025 年 9 月から無料
  （https://learn.microsoft.com/ja-jp/windows/apps/publish/whats-new-individual-developer ）
- 企業アカウントも 2026 年 5 月から無料
  （https://blogs.windows.com/windowsdeveloper/2026/05/07/publish-to-microsoft-store-as-a-company-now-with-free-registration-and-faster-onboarding/ ）
- Partner Center でアカウントを作成し、本人確認を済ませる

## 2. アプリの登録

1. Partner Center →「アプリとゲーム」→「新しい製品」→「MSIX または PWA アプリ」
2. アプリ名は `DriveFlow` を予約
3. 製品の ID（`Identity Name`）と `Publisher`（`CN=...`）が表示されるので、
   `packaging/AppxManifest.xml` の `Identity` をその値に置き換える

```xml
<Identity Name="tonbiattack.DriveFlow"
          Publisher="CN=2F14A66E-02DF-43E2-93E0-5C5900B38D2E"
          Version="2.9.0.0"
          ProcessorArchitecture="x64" />
```

予約済みの値（2026-12-07 時点）:

| 項目 | 値 |
| --- | --- |
| Store ID | 9MTXT2DWFQSS |
| Identity Name | `tonbiattack.DriveFlow` |
| Publisher | `CN=2F14A66E-02DF-43E2-93E0-5C5900B38D2E` |
| Package Family Name | `tonbiattack.DriveFlow_e28ksxe3fc9w4` |
| PublisherDisplayName | `tonbiattack` |

名前の予約は 3 か月以内に提出しないと無効になります（2027-03-07 頃まで）。

## 3. ストアの掲載情報

必要なもの:

| 項目 | 内容 |
| --- | --- |
| 説明 | `docs/store-listing.md` の下書きを使用 |
| スクリーンショット | 1366×768（16:9）。`docs/store-screenshots/` の `01-settings.png` / `02-confirm.png` / `03-result.png` / `04-progress.png` を使用（1〜10 枚） |
| アプリのアイコン | `packaging/assets/` のもの（提出時に自動） |
| カテゴリ | ユーティリティ / ファイル管理 |
| 年齢レーティング | IARC の質問票に回答（暴力・成人向けコンテンツは無し） |
| プライバシーポリシー | `docs/privacy.md` を GitHub Pages 等で公開した URL |
| サポート情報 | https://github.com/tonbiattack/multi-drive-copy/issues |
| ライセンス条項 | MIT（`LICENSE` へのリンクで可） |

## 4. パッケージのアップロード

1. Partner Center で新しい提出を作成
2. 「パッケージ」で `packaging\build-msix.ps1` が生成した
   `DriveFlow_<version>_x64.msix` をアップロード
3. 検証（Windows App Certification Kit）の結果を確認
4. 価格と配信地域を設定（無料 / 全世界）
5. 「公開」を押す

Store が署名・ホスティング・更新を担当するため、提出する MSIX は
未署名（`-Sign` なし）で問題ありません。

## 5. 公開後の更新

1. `Cargo.toml` の `version` を上げる（例: 2.1.0 → 2.1.1）
2. `packaging\build-msix.ps1` で `.msix` を作り直す
3. Partner Center で新しい提出を作成し、パッケージを差し替える
4. 変更点を「このバージョンの新機能」に書く

## 6. 公開前チェックリスト

- [ ] `cargo test` が全件成功する
- [ ] `packaging\build-msix.ps1` が成功し、`.msix` ができる
- [ ] `Add-AppxPackage -Register` で登録し、`driveflow.exe` から起動できる
- [ ] 設定画面で任意のドライブを選び、コピーが動く
- [ ] 「送る」の 3 項目が作られる（`ドライブに一括コピー` ほか）
- [ ] MSIX 版で「送る」のターゲットが `driveflow.exe` になる
- [ ] アンインストール後、`%APPDATA%\MultiDriveCopy` が残る（設定の引き継ぎ）
- [ ] プライバシーポリシーの URL が開ける
- [ ] スクリーンショットが最新の UI（DriveFlow 名・ドライブチップ）になっている

## 7. 補足: winget での配布

Store を使わない場合は、GitHub Releases の `.msix` またはポータブル zip を
winget-pkgs に登録する方法もあります。MSIX の方が更新が楽です。



## 掲載文の下書き（Partner Center に貼り付け）

**短い説明**（100 文字以内）

> ローカルフォルダを E/F/G などの複数ドライブへ一括コピーし、SHA-256 で一致を検証するバックアップツール。

**説明**

> DriveFlow は、写真やドキュメントなどのフォルダを、接続中の複数のドライブへまとめてコピーする Windows アプリです。
>
> ・「送る」メニューから、または画面へのドラッグ＆ドロップで起動
> ・コピー先のドライブは設定画面で選択（既定は E: F: G:）
> ・コピー後に SHA-256 で全ファイルを検証し、一致したものだけコピー元をゴミ箱へ移動
> ・競合・ZIP の重複・未接続のドライブがあるときだけ確認画面を表示
> ・長いパス（260 文字超）や日本語ファイル名にも対応
> ・CLI（mdc.exe）も同梱
>
> ごみ箱への自動移動は設定でオフにできます。コピー先のドライブが FAT32 の場合は 4GB を超えるファイルをコピーできません。

**機能（Features / 最大 20 個）**

- 複数ドライブへの一括コピー
- SHA-256 によるコピー検証
- 検証済みファイルの自動クリーンアップ
- 「送る」メニュー連携
- ドラッグ＆ドロップ
- ライト／ダークテーマ
- 長いパス対応
- コマンドライン版

**検索キーワード**

- バックアップ, コピー, ドライブ, バックアップツール, 検証, SHA-256, フォルダ同期

**システム要件**

- Windows 10 バージョン 2004（ビルド 19041）以降 / Windows 11
- x64
## 現在のパッケージ状態（2026-12-26、2.9.0）

- 生成物: `packaging/out/DriveFlow_2.9.0_x64.msix`（4,736,254 B / SHA-256 `D9ACA01B0327974EA1D8886A2E80B37E62B2BCC82A229A5DD10840218272A88F`）。署名なしで Partner Center にアップロードする。
- 更新提出の手順は [`store-submission.md`](store-submission.md) を参照。
- アイコン: `packaging/make-assets.ps1` で生成する新しいフォルダ＋矢印ロゴを `packaging/Assets` に同梱済み（44/150/310/ワイド/ストア/スプラッシュ）。アプリ本体の exe アイコンとプロパティも `build.rs`（winres）で埋め込み済み。
- 提出前チェック: スクリーンショット 4 枚（`assets/screenshots/store-*.png`）、`privacy.html` を公開して URL を設定、Partner Center の会社アカウント登録と商標確認。
- 動作確認済み: 2.5.0 時点で MSIX を開発モードで登録して起動、`DriveFlow` エイリアスからの SendTo、アンインストール後の再インストール。2.9.0 の MSIX はマニフェスト検証済み。
- 2.9.0 の変更点は [`store-listing.md`](store-listing.md) の「このバージョンの新機能（2.9.0）」を参照。