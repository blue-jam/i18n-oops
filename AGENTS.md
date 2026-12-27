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
- `backend/` はAPIのバイナリ（`main.rs`、`graphql.rs`、`auth.rs`）と検証対象のライブラリ（`lib.rs`）に分かれる。`accounts.rs`、`posts.rs`、`moderation.rs`、`community.rs`、`translations.rs`、`react.rs`、`withdraw.rs` が処理順序とトランザクションを組み立て、同名の `*_spec.rs` が操作の契約を持つ。SQLと行ロックは `backend/src/store/` と `sql.rs`、DBから読む行の型は `backend/rows/` に置く。
- `backend/src/api_policy.rs` に、認可、所有権、入力の制約、上限、状態の判断を置く。その仕様は `api_policy_spec.rs`、操作が共有する状態は `state.rs`、外部の型の指定は `verus_specs.rs` に置く。SQLを呼ぶ関数は `// TRUSTED:` を付けた仮定にし、結合テストで確認する。APIや振る舞いを変更するときは、契約と[レビュー用の性質](docs/implementation/api-properties.md)も更新する。

## 開発時の確認

- 意味のある変更ごとにコミットする。独立した目的の変更は別々のコミットに分け、コミットメッセージに変更の意図を書く。

- Rust 1.96.0で `cargo fmt --all --check` と `cargo clippy --locked --workspace --all-targets -- -D warnings` を実行する。Cargoの作業ディレクトリは `backend/`。スキーマはAPIを `--schema` で起動して `backend/schema.graphql` と照合する。
- `web/` では `npm run typecheck` と `npm run build` を実行する。スキーマを変更した場合は `npm run codegen` で型を更新する。
- 形式検証は PDD Kit 0.0.18（`~/.local/bin/pdd-kit`）と、同じ Verus 0.2026.11.29.f823b28、Rust 1.100.0 を使う。`backend/` が検証対象のクレート（`[package.metadata.verus]`）。`eval "$(pdd-kit tool env)"` のあと、リポジトリ直下で `node .github/pdd-kit/trust-gate.mjs verus --crate backend` を実行する。SPOT（`pdd_spot`）と反証（`pdd_refute`）は `api_policy.rs` 末尾の `spots` モジュールにある。1PasswordのFIFO（`.env`、`web/.env.local`）があるとコピーに失敗するため、除外した複製で実行する。`C_INCLUDE_PATH` や `CPLUS_INCLUDE_PATH` が設定されているとゲートが失敗するため、外して実行する。
- HTTP・DBの結合テストは新規の空のテストDBで `node scripts/smoke.mjs` を実行する。ループバック上のデバッグAPIとテスト用認証を使う手順は [README.md](README.md) を参照する。

## 再開時の確認

再開時は `git status` で作業ツリーの差分を確認する。公開環境でのGoogleログインとFirebase側の退会、GitHub Actions上の結果、公開運用の残項目は、実装・公開チェックリストと照合する。
