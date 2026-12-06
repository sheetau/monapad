const siteUrl = "https://sheetau.github.io/monapad";

export const locales = {
  en: {
    code: "en",
    ogLocale: "en_US",
    canonical: `${siteUrl}/`,
    title: "Monapad - The Text Editor That Thinks Like a Code Editor",
    shortTitle: "Monapad - The Text Editor That Thinks Like a Code Editor",
    description:
      "Monapad is a lightweight Windows text editor for everyday writing, built with Rust and GPUI. It pairs code-editor tools with a simple notation for headings, lists, and asides in plain text.",
    keywords: ["Monapad", "text editor", "code editor", "notes app"],
    previewAlt:
      "Monapad logo above the Studio Journal document in the Onyx theme",
    alternateName: [],
    replacements: [],
  },
  ja: {
    code: "ja",
    ogLocale: "ja_JP",
    canonical: `${siteUrl}/ja/`,
    title: "Monapad - コードエディタのように思考するテキストエディタ",
    shortTitle: "Monapad - コードエディタのように思考するテキストエディタ",
    description:
      "Monapadは、日々の執筆に向けてRustとGPUIで開発したWindows用の軽量テキストエディタです。コードエディタの編集機能を使いながら、文章向けの独自記法で見出しや箇条書き、補足を書き分けられます。",
    keywords: [
      "Monapad",
      "モナパッド",
      "テキストエディタ",
      "コードエディタ",
      "ノートアプリ",
    ],
    previewAlt: "Monapadのロゴと、OnyxテーマでStudio Journalを開いた編集画面",
    alternateName: ["モナパッド"],
    replacements: [
      ["Download", "ダウンロード"],
      [
        "Built to give you absolute control over your words, Monapad is the ultimate text editor.",
        "Monapadは、言葉を思いどおりに扱うために設計された究極のテキストエディタです。",
      ],
      ["Download for Windows", "Windows版をダウンロード"],
      ["Language designed for text", "文章のための記法"],
      [
        "Structured highlighting and heading-level folding give your writing shape. Navigate, scan, and manage long documents the way developers manage code.",
        "構造化されたハイライトと見出し単位の折りたたみで、文章に輪郭を与えます。開発者がコードを扱うように、長い文書を移動し、見渡し、管理できます。",
      ],
      [
        "Notes sidebar beside an open note",
        "ノート一覧と開いているノートの編集画面",
      ],
      ["Your notes, always there", "ノートはいつもそこに"],
      [
        "Zero-file management. Pure writing. Your notes save as you write, stay organized, and are ready the moment you need them.",
        "ファイル管理は不要。書くことだけに集中できます。ノートは自動で保存され、整理され、必要な瞬間にすぐ開けます。",
      ],
      ["Arrange your workspace", "文書を好きな配置で開く"],
      [
        "Drag a tab to any edge of a pane to split it. Combine horizontal and vertical splits and resize each pane. Move tabs between windows, or drag one outside to open a new window.",
        "タブをペインの上下左右の端にドラッグして、縦横の分割を自由に組み合わせられます。境界を動かせば各ペインの広さも調整できます。タブはウィンドウ間で移動でき、外にドラッグすると独立したウィンドウで開きます。",
      ],
      [
        "Three documents in Split View, with one pane on the left and two stacked on the right",
        "左に1文書、右に上下2文書を並べた3分割の編集画面",
      ],
      ["See exactly what changed", "変更がひと目でわかる"],
      [
        "Compare your working copy with the file on disk. Diff View highlights additions and deletions, so you can review your edits without losing track of the original.",
        "編集中の内容を、ディスク上のファイルと比較。Diff Viewは追加・削除した箇所をハイライトし、元の内容と見比べながら変更を確認できます。",
      ],
      [
        "Diff View highlighting removed lines in red and added lines in green",
        "Diff Viewで削除した行を赤、追加した行を緑で強調表示",
      ],
      ["The precision of a code editor", "開発者級の精度をもたらします"],
      [
        "Built on Zed’s editor, Monapad brings the powerful shortcut ecosystem and precise editing features directly to your writing workflow.",
        "Zedのエディタを基盤に構築。プログラミングに使われる強力なショートカット体系と精密な編集機能を、文章作成のワークフローへそのまま届けます。",
      ],
      [">Run<", ">実行<"],
      [
        "Type the name of a command to run.",
        "実行するコマンド名を入力します。",
      ],
      ["View common shortcuts", "主なショートカットを見る"],
      ["Find and Replace", "検索と置換"],
      ["Multi Cursor", "マルチカーソル"],
      ["Go to Symbol in Editor...", "エディターでシンボルに移動..."],
      ["Go to Heading", "見出しに移動"],
      ["Focus in the dark", "暗い環境でも集中"],
      [
        "Choose from five built-in dark themes, or customize the colors to suit your writing space.",
        "5種類のダークテーマから選べます。配色は好みに合わせてカスタマイズできます。",
      ],
      ["Learn about custom themes", "カスタムテーマについて見る"],
      ["Try Monapad now.", "Monapadを今すぐ試す。"],
      ["Releases", "リリース"],
      ["Contributing", "貢献"],
      ["License", "ライセンス"],
      ["Code of Conduct", "行動規範"],
      ["Privacy", "プライバシー"],
    ],
  },
};

export const alternates = {
  en: `${siteUrl}/`,
  ja: `${siteUrl}/ja/`,
  "x-default": `${siteUrl}/`,
};
