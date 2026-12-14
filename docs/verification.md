# 形式検証（Quint）: コピー検証とごみ箱移動の安全性

`specs/` の Quint モデルは、**「コピー元フォルダをごみ箱へ移してよいか」という判断**
だけを抽象化したものです。ファイル単位のコピーや UI は対象外です。

## 対象と不変条件

モデルの状態は「コピー先ドライブごとの結果」です。

| 変数 | 意味 |
| --- | --- |
| `dst[d].phase` | `idle` / `copying` / `verified` / `failed` / `skipped` / `protected` |
| `dst[d].evidence` | スキップの根拠: `unknown`（同名の存在だけ）/ `identical` / `differs` / `unreadable` |
| `dst[d].connected` | そのドライブが接続されているか |
| `dst[d].changed` | 検証後にコピー先が変更されたか |
| `movedAt` | 移動した瞬間の `dst` のスナップショット |
| `sourceMoved` / `movedWhileCanceled` | 移動の有無・移動時のキャンセル状態 |

移動の前提（strict）は、**すべてのドライブが次を満たす**ことです。

- `verified` かつ検証後に変更されていない、または
- `skipped` かつ内容が `identical` と確認済み

そして、未接続のドライブがなく、失敗したコピーがなく、キャンセルされていないこと。

| 不変条件 | 内容 |
| --- | --- |
| `moveJustified` | 移動したなら、その時点で全ドライブが上記の strict 条件を満たす |
| `moveRequiresIdentity` | スキップで移動したなら、全ドライブの根拠が `identical` |
| `moveRequiresNoUnclassifiedSkip` | 同名の存在だけ（`unknown`）では移動しない |
| `moveRequiresNoFailure` | 1 つでも `failed` があれば移動しない |
| `moveRequiresAllConnected` | 未接続のドライブがあれば移動しない |
| `moveRequiresVerifiedNotChanged` | 検証後に変更されたコピー先があれば移動しない |
| `moveRequiresNotCanceled` | キャンセルされた実行では移動しない |

移動後にドライブを抜いても不変条件が破れないよう、判定は `movedAt`（移動時点の
スナップショット）に対して行います。これは「安全性は移動という判断の性質であり、
その後の状態の性質ではない」ことを表しています。

## 実行方法

```powershell
# 型チェック
quint typecheck specs/copy_safety.qnt
quint typecheck specs/copy_safety_strict.qnt

# シミュレーション（ランダム探索）
quint run specs/copy_safety_strict.qnt --max-steps 24 --max-samples 3000 --invariant moveJustified
quint run specs/copy_safety_strict.qnt --max-steps 24 --max-samples 3000 --witnesses movedOnce

# 有限範囲のモデル検査（Apalache）
quint verify specs/copy_safety_strict.qnt --max-steps 12 `
  --invariant "moveJustified,moveRequiresIdentity,moveRequiresNoUnclassifiedSkip,moveRequiresNoFailure,moveRequiresAllConnected,moveRequiresVerifiedNotChanged,moveRequiresNotCanceled"

# 違反モデル（検出能力の確認）
quint verify specs/copy_safety_bug_nameonly.qnt   --invariant moveRequiresIdentity         --max-steps 10
quint verify specs/copy_safety_bug_nconnected.qnt --invariant moveRequiresAllConnected     --max-steps 10
quint verify specs/copy_safety_bug_nofailure.qnt  --invariant moveRequiresNoFailure        --max-steps 10
quint verify specs/copy_safety_bug_nochange.qnt   --invariant moveRequiresVerifiedNotChanged --max-steps 10
```

前提: Quint 0.35.0、Java 21（Apalache 0.62.4 は `quint verify` が自動取得）。

## 検証結果（2026-12-14, ローカル）

| 対象 | 結果 |
| --- | --- |
| strict モデル / シミュレーション 3000 トレース × 24 ステップ | 不変条件の違反なし |
| strict モデル / モデル検査 最大 12 ステップ・2 ドライブ | 不変条件の違反なし（約 37 秒） |
| `movedOnce`  witness | 3000 トレース中 5 トレースで到達（移動可能な経路が存在する） |
| `bug_nameonly`（同名だけで移動） | `moveRequiresIdentity` の反例を検出 |
| `bug_nconnected`（未接続を無視） | `moveRequiresAllConnected` の反例を検出 |
| `bug_nofailure`（失敗を無視） | `moveRequiresNoFailure` の反例を検出 |
| `bug_nochange`（検証後の変更を無視） | `moveRequiresVerifiedNotChanged` の反例を検出 |

探索範囲: ドライブ 2 台・最大 12 ステップ。ドライブ数・ステップ数を増やすと状態空間が
大きくなるため、安全性の確認はこの範囲で行い、**範囲外まで保証しない**。

## 反例と実装の回帰テスト

モデルで検出した反例に対応する実装側のテストを `src/verify.rs` に置いています。

| モデルの反例 | 実装のテスト |
| --- | --- |
| 同名 ZIP があるだけで移動 | `skip_existing_protects_source_by_default`, `skip_existing_is_protected_when_content_differs` |
| 内容を比較できない（壊れた ZIP） | `skip_existing_is_protected_when_the_zip_cannot_be_read` |
| 1 ドライブでも内容が違う | `skip_existing_is_protected_when_one_drive_differs` |
| コピー失敗がある | `skip_existing_is_protected_when_a_copy_failed` |
| 未接続のドライブがある | `skip_existing_is_protected_when_a_drive_was_missing` |
| 検証後にコピー先が変更 | `verified_file_is_not_moved_when_the_destination_changed` |
| スキップ根拠の ZIP が消えた | `skip_existing_is_protected_when_zip_disappeared` |

## モデル化の前提と、対象外

前提:

- `verified` は「コピー先のハッシュがコピー元と一致した」ことを表す（バイト一致とみなす）。
- 移動は 1 回だけの原子的な操作として扱う。
- ドライブの接続・切断は任意のタイミングで起こりうる（並列の完了順序は
  `step` の非決定的な選択で表現される）。

対象外（モデルでは保証しない）:

- 電源断・強制終了時の整合性（ごみ箱移動の途中状態）。
- Windows の Recycle Bin 実装（IFileOperation）の挙動そのもの。
- ハッシュ計算から移動までの OS レベルの TOCTOU。実装ではサイズと更新時刻の
  スナップショットで変更を検出するが、モデルでは `changed` として抽象化している。
- ファイル単位の再試行回数・タイムアウトなど、リトライの具体策。
- UI・並列コピーの性能。

## モデルを更新するとき

移動条件・スキップ条件・検証条件を変えるときは、**先にモデルを更新して
`quint verify` を通し、そのうえで実装とテストを直す**。モデルに合わせて
実装を直すのではなく、要求が変わった場合は仕様変更として扱う。