# R.S AllDir

[English](README.md) | [한국어](README.ko.md) | **日本語** | [中文](README.zh.md)

Rustと[GPUI](https://www.gpui.rs/)で作った高速なWindows用ファイルエクスプローラーです。
エクスプローラー、画像ビューアー、検索、PDFビューアーを1つのプログラムにまとめました。

> ⭐ 役に立ったら[このリポジトリにスター](https://github.com/redstarj/rs-alldir)をお願いします。ほかの人が見つけやすくなります。

📱 **Android版もあります:** [Android版をダウンロード](https://github.com/redstarj/rs-alldir-android-releases/releases/latest)。

![R.S AllDir デモ](docs/demo.gif)

![R.S AllDir スクリーンショット](docs/screenshot.png)

## 機能

- **パネル1〜4個**とタブ、アドレスバー、お気に入り、最近使ったフォルダー
- **ファイル一覧**: 名前・日付・種類・サイズの列、並べ替え、リスト/グリッド（サムネイル）表示、
  拡張子の色分け、フォルダーサイズ列（任意）
- **プレビュー**: 画像、テキスト、PDF（Windows内蔵のWindows.Data.Pdf、追加DLL不要）、
  Word / Excel / PowerPoint / ハングル（hwp, hwpx）文書の表と見出し、2ファイルの比較
- **即時検索**: ドライブ全体のファイル名インデックス（NTFS変更ジャーナルで最新に維持、
  任意でNTFSファイルテーブルを直接読む高速インデックス）。
  構文: `a | b`（または）、`!単語`（除外）、`(a|b) c`（グループ）、`ext:jpg;png`、
  `size:>10mb`、`date:today`、ワイルドカード`*`と`?`
- **文書内容検索**（任意）: 文書やテキストファイルの中身まで検索し、一致した箇所を表示。
  既定ではオフなので普段の検索は遅くなりません
- **アーカイブ**（zip、cbz、7z、cb7）: フォルダーのように開いて展開（パスワード対応）、
  zip/cbz内部の編集（追加・削除・名前変更・新規フォルダー）
- **ファイル操作**: Windowsの進行状況ウィンドウでコピー・移動・削除、
  ごみ箱への削除（Shift+Deleteで完全削除）、元に戻す、一括名前変更、ドラッグ＆ドロップ、
  重複ファイル検索（SHA-256）、2フォルダーの比較
- **ネットワーク（UNC）**: アドレスバーに`\\サーバー\共有`を入力、`\\サーバー`で共有一覧、
  ネットワークドライブの割り当て
- **ワークスペース**: パネル/タブ配置の保存と復元、パネルの同期ナビゲーション
- **内蔵テキストエディター**（F4）: Python、Rust、Markdownの強調表示、
  UTF-8 / UTF-16 LE / CP949の文字コードと改行をそのまま保存
- **右クリックメニュー**: 独自コマンドを上に、Windowsシェルメニューを下に。項目の非表示・並べ替え可
- **トレイ常駐**と検索のグローバルホットキー（既定Ctrl+Alt+Space）、Windows起動時に実行
- **表示言語**: English、한국어、日本語、简体中文。ダーク/ライトテーマ
- **自動更新**: GitHub Releasesで新しいバージョンを確認してインストール

## ダウンロード

[Releases](https://github.com/redstarj/rs-alldir/releases/latest)からダウンロードして展開し、
`rs-alldir`フォルダーの`rs-alldir.exe`を実行します（Windows 64ビット）。

| ファイル | 設定の保存場所 |
|---|---|
| `rs-alldir-<バージョン>-win-x64.zip`（通常版） | `%LOCALAPPDATA%\rs-alldir` |
| `rs-alldir-<バージョン>-win-x64-portable.zip`（ポータブル版） | プログラムの隣の`data`フォルダー |

コード署名がないため、Windowsが「不明な発行元」の警告を表示する場合があります。
このビルドはDirectX 11のみで描画します。OpenGLが必要な古いPCでは
[0.17.1](https://github.com/redstarj/rs-alldir/releases/tag/v0.17.1)を使ってください。

### Android版

スマートフォン向けの別アプリです（Android 8.0以降）。[Android版の配布ページ](https://github.com/redstarj/rs-alldir-android-releases)からAPKを入手してください。Android版のソースコードは公開していません。

## ショートカット（概要）

| キー | 動作 |
|---|---|
| Enter / Backspace | 開く / 上のフォルダー |
| Tab | パネル切り替え |
| Ctrl+T / Ctrl+W / Ctrl+Tab | 新規タブ / タブを閉じる / タブ切り替え |
| Ctrl+C / X / V / A | コピー / 切り取り / 貼り付け / すべて選択 |
| F2 / Ctrl+F2 | 名前変更 / 一括名前変更 |
| F4 | 編集 |
| F5 | 更新 (Ctrl+Rも可) |
| Ctrl+F5 / Ctrl+F6 | 反対パネルへコピー / 移動 |
| Delete / Shift+Delete | 削除（ごみ箱） / 完全削除 |
| Ctrl+Z | 元に戻す |
| Ctrl+Shift+N | 新規フォルダー |
| Ctrl+L / Ctrl+F / Ctrl+Shift+F | パス入力 / 検索 / 検索ウィンドウ |
| Ctrl+, | 設定 |

ショートカットは設定で変更できます。

## ビルド

```powershell
cargo +nightly build --release
```

Rust nightlyとVisual Studio C++ビルドツールが必要です（GPUIがnightlyを要求します）。

## バージョン履歴

[CHANGELOG.en.md](CHANGELOG.en.md)（英語）/ [CHANGELOG.md](CHANGELOG.md)（韓国語）

## ライセンス

[MIT + Commons Clause](LICENSE)。個人・会社とも無料で使用・修正・再配布できますが、
販売はできません。その制限のため、OSI定義の「オープンソース」ライセンスではありません。
サードパーティ部品は[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)を参照してください。
