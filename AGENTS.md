# i18n Oops

## プロジェクトの概要

日常で見つけた国際化のつまずきを、画像と本文で共有する日英対応のサービス。R1では Google ログインから利用者登録し、画像付きの投稿を作成してXで共有できる。共有先の一覧・詳細・画像は未ログインで閲覧できる。問い合わせは公開、通報は利用者向け、通報や問い合わせの対応・投稿の非表示・基本タグの管理は専用の管理者アカウントで行う。

- [起動と運用](README.md)
- [要件定義](docs/requirements/README.md)
- [実装・公開チェックリスト](docs/implementation/README.md)
- [デザインシステム](DESIGN.md)
- [APIごとの性質と検証境界](docs/implementation/api-properties.md)

## コードの構成

- `web/` は Next.js、TypeScript、Firebase Authentication。日英のルートは `web/app/[locale]/` にある。フロントエンドの変更前に [web/AGENTS.md](web/AGENTS.md) を確認する。
- `backend/` は Rust、Axum、async-graphql、SQLx、PostgreSQL 18。HTTP入口は `backend/src/main.rs`、GraphQLリゾルバは `backend/src/graphql.rs`。入口では入出力と認証済みの利用者情報をサービスに渡す。
- `backend/src/accounts.rs`、`posts.rs`、`moderation.rs` は処理順序とトランザクションを組み立てるサービス。SQLと行ロックは `backend/src/store/`、DBとAPI間のデータ型は `backend/src/models.rs` に置く。
- `backend/src/api_policy.rs` に、認可、所有権、入力の制約、上限、状態の判断を置く。契約は同じ関数に書き、仕様用の補助関数は `backend/src/verus_specs.rs`（検証時のみ）に置く。Verus は本番が使う同じ関数本体を検証する。SQL・HTTP・Firebaseとの接続は結合テストや実機確認で扱う。APIや振る舞いを変更するときは、レビュー用の性質も日本語で更新する。

## 開発時の確認

- 意味のある変更ごとにコミットする。独立した目的の変更は別々のコミットに分け、コミットメッセージに変更の意図を書く。

- Rust 1.96.0で `cargo fmt --check` と `cargo clippy --locked --all-targets -- -D warnings` を実行する。Cargoの作業ディレクトリは `backend/`。スキーマはAPIを `--schema` で起動して `backend/schema.graphql` と照合する。
- `web/` では `npm run typecheck` と `npm run build` を実行する。スキーマを変更した場合は `npm run codegen` で型を更新する。
- 形式検証は PDD Kit 0.0.18（`~/.local/bin/pdd-kit`）と、同じ Verus 0.2026.11.29.f823b28、Rust 1.100.0 を使う。`backend/` が検証対象のクレート（`[package.metadata.verus]`）。`eval "$(pdd-kit tool env)"` のあと、リポジトリ直下で `node .github/pdd-kit/trust-gate.mjs verus --crate backend` を実行する。SPOT（`pdd_spot`）と反証（`pdd_refute`）は `api_policy.rs` 末尾の `spots` モジュールにある。1PasswordのFIFO（`.env`、`web/.env.local`）があるとコピーに失敗するため、除外した複製で実行する。
- HTTP・DBの結合テストは新規の空のテストDBで `node scripts/smoke.mjs` を実行する。ループバック上のデバッグAPIとテスト用認証を使う手順は [README.md](README.md) を参照する。

## 再開時の確認

R1の画面・遷移の実装に続き、APIの性質の記述とバックエンドの分離をローカルで進めた。再開時は `git status` で作業ツリーの差分を確認する。公開環境でのGoogleログインとFirebase側の退会、GitHub Actions上の結果、公開運用の残項目は、実装・公開チェックリストと照合する。

作業停止時点で、Rustの整形・Clippy・スキーマ照合、Linux x86-64のVerus検証（31項目）、新規PostgreSQLを使ったHTTP・DB結合テストは通過した。変更は作業ツリーに保存してある。
