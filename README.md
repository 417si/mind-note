# Mind Note

メニューバーに住む、何にでもなるメモ。Mac はネイティブアプリ（Tauri）、iPhone はホーム画面に置く Web アプリ。
同期は GitHub の非公開リポジトリ（`mind-note-vault`）を使います。サーバーはいりません。

## 使い方

`⌃⇧A`（Control+Shift+A）で、カーソルのそばに入力欄が出ます。種類を打って Enter。

| 打つ | なるもの |
|---|---|
| `memo` | メモ |
| `doc`（document） | 文書。Markdown で書いて「見る」で整えて表示 |
| `board` | ホワイトボード（Mac のみ編集） |
| `todo` | やること |
| `calendar`（cal） | カレンダー |
| `chat` | 送る文の下書き。ローカル LLM が自分っぽく書ける |
| `prompt`（pr, pl） | プロンプトの下書き |
| `lm` | ローカル LLM（Ollama）と話す。`lm こんにちは` のように続けて打っても OK |
| `library`（lib） | ライブラリ |
| `private` | 学習に使わないドキュメント |

`memo todo` のように並べると 1 つのドキュメントに一緒に入ります。メモの中で `/todo` と打って Enter でも足せます。

## 同期のしくみ

- 1 つのメモ = `mind-note-vault` の `.mindnote/docs/<id>.json`（元データ）
- 読める形のコピー = `<種類>/<フォルダ>/<タイトル>.md`、目次 = `Mind Note.md`
- 書いて数秒止まると 1 回の commit で push。開いたときと 45 秒ごとに pull。
- 同じメモを 2 台で同時に直したときは、新しく直した方が残ります。

## Mac に入れる

[Releases](../../releases/latest) から `MindNote-mac.zip` をダウンロードし、ダウンロードフォルダで展開してから：

```sh
bash ~/Downloads/MindNote/install.sh
```

初回は GitHub のトークン（`mind-note-vault` の Contents を Read and write にした fine-grained token）を入れます。
ローカル LLM を使うなら [Ollama](https://ollama.com/download) を入れて `ollama pull qwen2.5:7b`。

## iPhone で使う

Safari で GitHub Pages のページを開き、共有 → 「ホーム画面に追加」。同じトークンを入れます。

## 開発

```sh
npm install
npx tauri dev                    # Mac で動かす
npm run build:mac                # ユニバーサル版の .app を作る
```

- `web/` 画面（Mac と iPhone で共通、ビルド不要の 1 ファイル）
- `src-tauri/` Mac のネイティブ部分（ウインドウ、メニューバー、ショートカット、ファイル、Ollama）
- push すると GitHub Actions が Mac 版の zip を Releases に、iPhone 版を GitHub Pages に出します。
