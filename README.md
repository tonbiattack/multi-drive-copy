# DriveFlow

右クリック →「送る」から、決めておいたドライブへまとめてコピーする Windows アプリです。
コピー元でファイルやフォルダを選び、「送る」→「ドライブに一括コピー」を選ぶだけで、
登録したパターンの相対パスを保ったまま複数のドライブへ並列コピーします。
検証とごみ箱への移動を有効にしておけば、1 クリックで「コピー → 検証 → 元データをごみ箱へ」まで終わります。

Rust 製の単一 exe です（GUI 版 `mdcw.exe` とコンソール版 `mdc.exe`）。

## 画面

| 設定画面 | 実行確認 |
| --- | --- |
| <img src="docs/store-screenshots/01-settings.png" alt="設定画面" width="480"> | <img src="docs/store-screenshots/02-confirm.png" alt="実行確認" width="480"> |

<img src="docs/store-screenshots/03-result.png" alt="コピー結果" width="720"> <img src="docs/store-screenshots/04-progress.png" alt="コピー中" width="720">

プリセットごとに保存先の相対パスとコピー先ドライブを決めておき、「送る」から 1 回で実行します。
競合や ZIP の重複があるときだけ確認画面が出ます。

## 主な機能

| 機能 | 説明 |
| --- | --- |
| 「送る」1 回で実行 | 既定パターンを登録しておけば、選んで送るだけで実行。初回だけ確認が出ます |
| 任意のドライブへ | コピー先ドライブをチップで選択。未指定なら従来どおり E: / F: / G: |
| 長いパスのコピー | 260 文字を超えるパスやファイル名でもコピーできます（`\\?\` を自動付与） |
| 並列コピー | コピー先のドライブごとに 1 スレッドで並列に書き込みます |
| 大量のファイル | 画面へのドラッグ&ドロップなら「送る」の文字数上限を受けません |
| 衝突の扱い | 上書き・スキップ・別名保存を選べます。ZIP の重複は既定でスキップ |
| 検証とごみ箱移動 | SHA-256 でコピーを照合し、一致した分だけコピー元をごみ箱へ移動 |
| 検証ログ | 不一致・保護・移動の結果を `%APPDATA%\MultiDriveCopy\logs` に記録 |
| コマンドライン | `mdc.exe` でパターン実行、`--console` で確認なし実行 |
| 「送る」の自動同期 | 設定を保存すると「送る」項目を作り直します（MSIX 版でも起動時に同期） |
| ライト／ダーク表示 | Windows のテーマに合わせて起動。設定画面フッターで切り替えでき、選んだ表示は保存されます |

## 動作環境

- Windows 10 バージョン 2004（ビルド 19041）以降 / Windows 11、x64
- ポータブル版は追加ランタイム不要（Rust の単一 exe）
- ビルドには Rust ツールチェーン（MSVC）と PowerShell 7（MSIX の作成時のみ）
- MSIX 版は Windows の「送る」へ書き込むためフルトラストで動作します

## インストール

### Microsoft Store（MSIX）

Store 版は `packaging/` の MSIX として提出します（準備中）。
手元の MSIX を試す場合は、開発者モードを有効にして次のどちらかを使います。

```powershell
# マニフェストから登録（開発者モードのみ）
Add-AppxPackage -Register .\packaging\out\layout\AppxManifest.xml
```

または `packaging\build-msix.ps1 -Sign` で作った署名済み MSIX をインストールします
（自己署名証明書を信頼済みルートに置く必要があります）。

インストールすると `driveflow.exe` がアプリ実行エイリアスとして使えるようになります。

### ポータブル（zip / リポジトリから）

```powershell
git clone https://github.com/tonbiattack/multi-drive-copy.git
cd multi-drive-copy
.\Install.ps1
```

`Install.ps1` は次を行います。

1. `cargo build --release --locked` でビルド
2. `mdc.exe` / `mdcw.exe` を `%LOCALAPPDATA%\Programs\MultiDriveCopy` へ配置
3. 「送る」に `ドライブに一括コピー`（既定パターンで実行）と `ドライブに一括コピー（設定）` を作成
4. スタートメニューに `DriveFlow（設定）` を作成

ビルド済みなら `.\Install.ps1 -SkipBuild`、削除は `.\Uninstall.ps1` です。

## 使い方

### 設定を開く

- スタートメニューの `DriveFlow（設定）`
- または右クリック →「送る」→「ドライブに一括コピー（設定）」

### パターンを登録する

1. 「新規」でプリセットを作り、名前と保存先の相対パスを入れます
2. 「コピー先ドライブ」のチップでドライブを選びます（未指定なら E: / F: / G:）
3. 必要なら「コピー後、検証してからコピー元をごみ箱へ移動」を有効にします
4. 「このパターンを既定にする」を有効にすると、次回から「送る」→「ドライブに一括コピー」だけで実行できます
5. 大量のファイル（「送る」の文字数上限を超える数）は、DriveFlow の画面へドラッグ&ドロップします
5. 「保存」で保存し、「保存して送るを更新」で「送る」項目を作り直します

### 2 回目以降は 1 操作

コピー元でファイルやフォルダを選び、右クリック →「送る」→「ドライブに一括コピー」。
既定パターンが使われ、確認は最初の 1 回だけです。
検証とごみ箱移動が有効なら、検証がすべて成功した時点で自動的に元データがごみ箱へ移ります。

### 設定画面から実行する

「送る」→「ドライブに一括コピー（設定）」で設定を開き、プリセットを選んで「実行」でも同じ処理を行えます。

### 一度にたくさん送るとき（ドラッグ&ドロップを使う）

Windows の「送る」は、選んだファイルのパスを 1 本のコマンドラインにしてアプリを起動します。
この長さは **32,767 文字**までなので、ファイル名が長いものを 400〜500 個ほどまとめて送ると、
アプリが起動する前に次のエラーが出ます。

```text
C:\Users\<ユーザー>\AppData\Local\Programs\MultiDriveCopy\mdcw.exe
ファイル名または拡張子が長すぎます。
```

これはアプリ側では回避できません（起動前に Windows / Explorer が失敗しています）。

**大量のファイルは、DriveFlow の画面にドラッグ&ドロップしてください。**

- 設定画面を開いたまま、Explorer からファイルやフォルダを選んで DriveFlow の上で離す
- いま選んでいるプリセット（未選択なら既定のプリセット）で、そのままコピーが始まります
- ドロップはコマンドラインを使わないので、**32,767 文字の制限がありません**（数百〜数千個でも可）
- コピー中は受け付けません。終わってから次の分をドロップしてください

ドロップ以外の方法: 対象をフォルダにまとめて**そのフォルダを 1 つ送る**か、
数十個ずつに分けて送ってください。フォルダを送れば中身はいくつでもコピーできます。

## コマンドライン

```powershell
# 既定パターンの内容を確認なしで実行（コンソール版）
mdc.exe --console -Preset "バックアップ" "C:\Users\me\Pictures"

# GUI を出さずに実行し、検証まで行う
mdc.exe --console -Recycle -Preset "バックアップ" .\Pictures

# 設定画面を開く
mdcw.exe -OpenSettings
```

| オプション | 説明 |
| --- | --- |
| `-Preset <name>` | 実行するプリセット名 |
| `-OpenSettings` | 設定画面を開く |
| `-Recycle` | コピー後に検証してコピー元をごみ箱へ移動 |
| `-Conflict skip\|overwrite\|rename` | 競合時の扱い（既定は対話） |
| `--console` | コンソール版として実行（`mdc.exe` のときだけ有効） |

PowerShell の `-WindowStyle`・`-ExecutionPolicy`・`-File`・`-NoProfile`・`-STA` は
ショートカット互換のため読み飛ばします。

## 設定ファイル

`%APPDATA%\MultiDriveCopy\presets.json`（UTF-8、BOM 許容）。

```json
{
  "presets": [
    { "name": "バックアップ", "path": "Backup", "drives": ["C"], "recycle": true },
    { "name": "写真", "path": "Main\\Pictures" }
  ],
  "lastSelectedPreset": "バックアップ",
  "defaultPreset": "バックアップ"
}
```

- `drives` を省略（または空）にすると E: / F: / G: を使います（1.x と同じ）
- `recycle` は `true` のときだけ書かれます
- 設定画面で保存すると、書き込みは一時ファイル経由の置き換えで行います

## 検証とごみ箱移動

コピー後にファイルごとに SHA-256 を照合します。

| 状態 | 意味 |
| --- | --- |
| 検証済み | コピー先すべてでサイズとハッシュが一致 |
| 不一致 | サイズまたはハッシュが一致しない |
| 保護 | 読み取れない（使用中・アクセス拒否・再解析ポイントなど） |
| 変更 | コピー後にコピー元が変わったため移動しない |
| 移動済み | ごみ箱への移動に成功 |
| 移動失敗 | ごみ箱へ移動できなかった |

ログは `%APPDATA%\MultiDriveCopy\logs\verify-yyyyMMdd-HHmmss-fff.log` に残ります。

## 性能の目安

3000 ファイル / 60 MB を外付け SSD（USB, exFAT）へコピーした実測です。

| 処理 | 時間 |
| --- | --- |
| コピー（同梱の並列処理） | 7〜14 秒（デバイス依存） |
| コピー + 検証 + ごみ箱移動（300 MB / 12 ファイル） | 3.4 秒 |
| 参考: PowerShell の `Get-FileHash`（300 MB を 1 回） | 10 秒 |

小さいファイルのコピーはデバイス側の速度に律速されます。SHA-256 の照合は並列化しているため、
`Get-FileHash` を 1 件ずつ呼ぶより大幅に速くなります。

## 1.x からの移行

設定ファイルの場所と `presets.json` の形式は 1.x と同じです。そのまま引き継げます。
1.x の `MultiDriveCopy.ps1` / `MultiDriveCopy.Core.ps1` は同梱していません（このリポジトリからは削除済み）。
「送る」の項目は 1.x の `E F G に一括コピー` から `ドライブに一括コピー` に変わります。
初回起動時（またはインストール時）に作り直されます。

## アンインストール

```powershell
# ポータブル版
.\Uninstall.ps1

# MSIX 版
Get-AppxPackage DriveFlow | Remove-AppxPackage
```

MSIX 版は「送る」のショートカットを自動では消しません。不要なら削除するか、
設定画面の「「送る」項目を削除」を使ってください。設定ファイル
(`%APPDATA%\MultiDriveCopy`) はどちらの場合も残ります。

## 開発

```powershell
cargo build --release        # mdcw.exe（GUI）/ mdc.exe（コンソール）
cargo test                   # 35 件
cargo fmt
```

| ファイル | 役割 |
| --- | --- |
| `src/gui.rs` | eframe/egui の画面（設定・実行確認・進捗・結果） |
| `src/cli.rs` | 引数解析とコンソール実行 |
| `src/config.rs` | `presets.json` の読み書きと起動モードの決定 |
| `src/engine.rs` | コピー計画と並列コピー |
| `src/verify.rs` | SHA-256 の照合、ごみ箱移動、検証ログ |
| `src/drives.rs` | コピー先ドライブの列挙 |
| `src/shortcuts.rs` | 「送る」ショートカットの作成 |
| `src/pathutil.rs` | `\\?\` 付きの長いパス操作 |
| `src/recycle.rs` | ごみ箱への移動 |
| `packaging/` | MSIX（マニフェスト・ロゴ・ビルドスクリプト） |

Microsoft Store への提出準備は [`docs/store-publishing.md`](docs/store-publishing.md) を参照してください。

## ライセンス

MIT。詳細は [LICENSE](LICENSE) を参照してください。

プライバシーポリシー: <https://tonbiattack.github.io/multi-drive-copy/privacy.html>



