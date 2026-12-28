# i18n Oops

日常で見つけた国際化のつまずきを、画像付きの事例として共有するサービスです。

R1では、誰でもGoogleログインから利用者登録し、画像付きの事例を投稿できます。運営者本人も共通の登録画面を使います。通報対応、投稿の非表示、基本タグ管理には、別のGoogleアカウントで `/admin` にログインします。

## ローカル起動

Node.js 24、npm 11、Rust 1.96 以降、C/C++ ビルドツール、CMake、OpenSSL 開発ライブラリと PostgreSQL 18 が必要です。macOS では Homebrew の `openssl@3`、Ubuntu では `libssl-dev` と `pkg-config` を使えます。

```sh
docker compose up -d postgres
(cd web && npm ci --ignore-scripts)
```

設定ファイルを新規作成する場合は、`backend/.env.example` と `web/.env.example` をそれぞれ `backend/.env` と `web/.env.local` にコピーします。1Password Environmentsで同じパスにマウントしている場合は、対応する環境の変数を1Passwordで設定します。バックエンド用の環境には `DATABASE_URL` を設定してください。起動時にアクセス確認が表示されたら承認します。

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

### Googleログインと利用者登録

FirebaseプロジェクトでGoogleログインを有効にし、利用するドメインを承認済みドメインに追加します。Webアプリの設定を `web/.env.local` の `NEXT_PUBLIC_FIREBASE_*` に、同じプロジェクトIDを `backend/.env` の `FIREBASE_PROJECT_ID` に設定します。退会でFirebaseアカウントを削除するため、サーバーからIdentity Toolkit APIを利用できる同プロジェクトのAPIキーを `FIREBASE_WEB_API_KEY` に設定します。公開環境ではWeb側の `SITE_ORIGIN` にサイトのHTTPSオリジンを指定します。HTTPSのオリジンを指定すると、WebはHSTSを返し、HTTPの読み込みをHTTPSに切り替えます。`sitemap.xml` は新しい投稿から最大約1,000件を載せ、1時間キャッシュします。問い合わせを送信元ごとに制限するには、Web側の `CLIENT_IP_HEADER` に、前段のリバースプロキシがクライアントのIPで上書きするヘッダー名（`x-real-ip` など）を指定します。未設定の場合は全体の上限だけが働きます。APIは `x-client-ip` を信用するため、外部から直接接続できないアドレスで待ち受けます。Next.jsの公開用Firebase設定はビルド時に読み込まれます。

[ログイン・投稿画面](http://localhost:3000/ja/account)でGoogleログインし、表示名とユーザーIDを登録して投稿します。試作で保存した投稿と画像は既存URLから閲覧でき、投稿の所有権と投稿枠は試作と分離されます。

### 管理者の設定

1. 投稿用とは別のGoogleアカウントを用意し、パスキーまたはセキュリティキーを設定します。
2. [管理ログイン](http://localhost:3000/admin)で管理専用アカウントを選び、Firebase ConsoleのAuthenticationから対応するUIDを取得します。
3. マイグレーション後のPostgreSQLで、取得したUIDに管理権限を付与します。既存の利用者アカウントは管理専用アカウントに昇格できません。

```sql
INSERT INTO identities (firebase_uid, kind, enabled)
VALUES ('FIREBASE_ADMIN_UID', 'admin', true)
ON CONFLICT (firebase_uid) DO UPDATE SET enabled = true
WHERE identities.kind = 'admin'
RETURNING firebase_uid;
```

1行返ったことを確認します。管理権限を取り消すときは、管理専用UIDの区分を保持したまま無効にします。この更新後、発行済みのトークンでも管理リクエストは拒否されます。

```sql
UPDATE identities
SET enabled = false
WHERE firebase_uid = 'FIREBASE_ADMIN_UID' AND kind = 'admin';
```

権利侵害・個人情報の連絡は問い合わせフォームまたは通報から受け付けます。管理画面で対象投稿を確認し、必要に応じて投稿IDまたはURLから非表示にします。非表示後は公開ページと画像URLが開けなくなったことを確認し、対応後に問い合わせを確認済みにします。問い合わせへの返信は、記載された返信先に運営者が行います。

退会時は、アプリのアカウント・投稿・画像を先に削除し（本人が送った通報は紐付けを外して残します）、続いてFirebaseアカウントを削除します。Firebase側の削除が失敗した場合は再認証して再試行できます。退会済みUIDのハッシュを一時的に保持し、古い認証情報での再登録を防ぎます。Firebase側の削除が完了した記録は30日後に自動消去します。公開前に、復元時も退会や非表示を反映できる手順を確認してください。

## スキーマ・動作確認

```sh
cargo run --quiet --locked --manifest-path backend/Cargo.toml -- --schema > backend/schema.graphql
(cd web && npm run codegen && npm run typecheck && npm run build)
```

統合テストは `psql` と、日次上限が初期値の空のテスト用DBを使います。ループバック上のデバッグAPIでFirebaseを未設定にし、APIとテストに同じ `DATABASE_URL` と3つのテスト用トークンを渡します。各トークンは `openssl rand -hex 32` で個別に生成し、`LOCAL_TEST_MEMBER_TOKEN`、`LOCAL_TEST_OTHER_TOKEN`、`LOCAL_TEST_ADMIN_TOKEN` に設定します。APIとWebの起動後に `node scripts/smoke.mjs` を実行します。Webのポートが異なる場合は `SMOKE_ORIGIN` を設定します。公開環境ではRustをリリースビルドします。

## プロジェクト文書

- [要件定義](docs/requirements/README.md)
- [実装・公開チェックリスト](docs/implementation/README.md)
- [デザインシステム](DESIGN.md)
- [公開環境へのデプロイ](docs/operations/deploy.md)
- [バックアップと復元](docs/operations/backup.md)
