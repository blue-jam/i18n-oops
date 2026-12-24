# i18n Oops

日常で見つけた国際化のつまずきを、画像付きの事例として共有するサービスです。このリポジトリは要件 v0.2 の R1 開発の初版です。

## ローカル起動

Node.js 24、npm 11、Rust 1.96 以降、C/C++ ビルドツール、CMake、OpenSSL 開発ライブラリと PostgreSQL 18 が必要です。macOS では Homebrew の `openssl@3`、Ubuntu では `libssl-dev` と `pkg-config` を使えます。

```sh
docker compose up -d postgres
cp backend/.env.example backend/.env
cp web/.env.example web/.env.local
(cd web && npm ci --ignore-scripts)
```

別々のターミナルで起動します。API は起動時に DB マイグレーションを適用します。

```sh
cd backend
cargo run --locked
```

```sh
cd web
npm run dev
```

[日本語のトップ](http://localhost:3000/ja) または [英語のトップ](http://localhost:3000/en) を開きます。

### ローカルで投稿を試す

`openssl rand -hex 32` で開発用トークンを生成し、`backend/.env` の `LOCAL_OPERATOR_TOKEN` に設定します。API を再起動し、[運営者メニュー](http://localhost:3000/ja/operator) で同じ値を入力します。この経路はループバックにバインドした Rust のデバッグビルドと Next.js の開発画面で利用できます。公開環境では Rust をリリースビルドします。

### Firebase の Google ログイン

Firebase プロジェクトで Google ログインを有効にし、利用するドメインを承認済みドメインに追加します。Web アプリの設定を `web/.env.local` の `NEXT_PUBLIC_FIREBASE_*` に、同じプロジェクト ID を API の `FIREBASE_PROJECT_ID` に設定します。公開環境では `SITE_ORIGIN` にサイトの HTTPS オリジンを指定します。Next.js の公開用 Firebase 設定はビルド時に読み込まれます。

Google で初回ログインした運営者の UID を Firebase Console から取得し、マイグレーション後の PostgreSQL で登録します。権限を無効にする際は該当行の `enabled` を `false` に更新します。

```sql
INSERT INTO operators (firebase_uid) VALUES ('FIREBASE_UID')
ON CONFLICT (firebase_uid) DO UPDATE SET enabled = true;
```

Rust 側で Firebase が署名した ID トークンを検証し、DB の運営者権限と投稿所有権を照合します。Google のメールアドレスや写真はアプリの DB に保存しません。[Firebase ID トークンの検証仕様](https://firebase.google.com/docs/auth/admin/verify-id-tokens)

## 現在の実装

- 日英 UI、新着順のページ送り、個別投稿と画像の拡大表示、X 共有・URL コピー、SSR の OGP と X Cards。共有の固定リンクには `/{ja|en}/posts/{id}` を使用し、`/posts/{id}` は日本語版に転送します。
- 画像付き投稿と所有者による削除。本文を書記素クラスタ・UTF-8バイト数の両方で検証します。画像は JPEG・PNG・WebP を受け付け、1枚10 MB・最大4枚、展開後2,400万ピクセルを上限とし、長辺4,096 px以下のJPEGとサムネイルに再エンコードします。EXIF を含む入力メタデータは引き継ぎません。
- 上限は UTC 日付で運営者ごとに初期値20件です。`site_settings.daily_post_limit` の更新で変更でき、投稿削除では枠を戻しません。初版では投稿と画像を同じ PostgreSQL トランザクションで保存・削除します。
- Rust の GraphQL API が一覧・詳細・権限確認・削除を担当します。画像付き作成は容量制限付きの multipart API、画像配信は読み取り専用 HTTP エンドポイントです。Next.js は同一オリジンの API 経由でブラウザーからのリクエストを転送します。
- [デザインシステム](DESIGN.md) と、ロックファイルを使う CI を用意しています。npm の解決時と crates.io の CI チェックで、公開後7日間の待機期間を適用します。緊急修正の例外はレビューで理由と対象バージョンを記録します。
- RustSec 監査で除外している2件は `Cargo.lock` に記録される SQLx のオプション依存（SQLite の `libsqlite3-sys`、MySQL の `rsa`）です。CI はこれらがビルド依存グラフに入った場合に失敗します。

### スキーマ・動作確認

```sh
cargo run --quiet --locked --manifest-path backend/Cargo.toml -- --schema > backend/schema.graphql
(cd web && npm run codegen && npm run typecheck && npm run build)
```

統合テストは日次上限が初期値の空のテスト用DBを使います。デバッグAPIとWebを起動した状態で、APIと同じ `LOCAL_OPERATOR_TOKEN` を環境変数に設定して `node scripts/smoke.mjs` を実行します。Webのポートが異なる場合は `SMOKE_ORIGIN` を設定します。

## 公開までに残る作業

Firebase の実プロジェクトと公開ドメインでの認証、X の実機でのカード表示、外部画像ストレージの採否・上限、バックアップと復元試験、問い合わせフォーム、正式な利用規約・プライバシーポリシー、公開環境の構築。R2・R3 の一般参加・翻訳機能は後続です。
