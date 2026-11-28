# Monapad の翻訳

設定の「言語」で表示言語を切り替えられます。各言語の JSON はビルド時に実行ファイルへ組み込まれます。既存の訳を直すには該当言語の JSON を編集してください。

## 表示箇所と公開条件

| 表示箇所 | 文言と操作を調べる場所 | 表示条件 |
| --- | --- | --- |
| コマンドパレット | native/src/palette.rs の各 entry と対応するアクション・引数 | 公開一覧にあり、現在のフォーカスで利用できる操作。パレットとショートカットは同じアクションを実行 |
| ファイル・タブ・分割 | chrome.rs、tab_strip.rs、pane_zoom.rs、Zed の workspace/pane パッチ | タブの状態と現在のペインに従って表示。拡大中は元に戻す操作を表示 |
| ノート一覧 | note_titles.rs、note_actions.rs、project_panel パッチ | ノートのコピー・変換は対象ファイルの選択時に表示 |
| 差分・マージ | disk.rs の DiskActions | 作業中の文書、保存済みの内容、ディスク上の状態から可否を判定 |
| 検索・置換・プレビュー | search、picker、markdown_preview のパッチ | 文書内検索と全文検索、検索と置換ではアクションや引数を区別 |
| 設定・ステータスバー | appearance.rs、shell.rs、status.rs、各 selector のパッチ | 設定名と現在値を別に翻訳。選択肢やファイル名を含むメッセージには名前付き変数を使用 |

同じキーの使用箇所は native/src と native/patches 内で検索できます。Git・ターミナル・開発者用の操作は公開一覧から除外しています。履歴とキーバインドは表示名の変更後も同じ操作を参照します。

## 文言の追加

1. 同じ操作のキーを en-US.json で検索します。新しい操作には機能と用途が分かるキーを付け、全7言語へ追加します。
2. 旧 Monapad に同じ操作があれば、Git 履歴の src/locales にある用語を優先します。汎用編集操作は VS Code の対応する機能と言語パックを参照します。sources.json に旧キー、VS Code のモジュールとキー、または Monapad 固有の文言であることを記録します。
3. native/src の画面では locale::label または locale::text、Zed 側の表示箇所では ui::localized を使います。言語変更が反映されるように表示時に解決します。ファイル名や件数は {name}、{count} などの名前付き変数で渡し、ui::format_message で展開します。変数の順序は訳文ごとに変えられます。
4. パレットで公開する操作は native/src/palette.rs に表示キーとアクションを登録します。同じアクションの2件目の名前は検索用の別名になります。引数が異なるアクションは別項目として表示します。

## 検証

リポジトリのルートで `python native/tests/locales.py` を実行すると、重複キー、欠訳、名前付き変数、出典、表示キーの参照を検査します。リリースビルド後に `python native/tests/localization.py output/Monapad/Monapad.exe` を実行すると隔離環境で7言語を切り替えて操作を確認します。第2引数にフォルダーを指定すると画面を保存できます。

VS Code 言語パックの訳文は MIT ライセンスです。参照版と再配布条件は以下から確認できます。[言語パック](https://github.com/microsoft/vscode-loc/tree/62d5443b567022539ba6e8565b0f43f5f6b3682b/i18n) · [同梱ライセンス](../LICENSE-VSCODE-LOC)
