# 公開環境へのデプロイ（Coolify）

[`compose.production.yaml`](../../compose.production.yaml) で Web、API、PostgreSQL をまとめてデプロイします。外に公開するのは Web だけです。`compose.yaml` はローカル開発用のDBで、公開環境には使いません。

## Coolifyの設定

1. このGitリポジトリの `main` からリソースを作り、ビルド方式に **Docker Compose** を選びます。
2. Docker Compose Location を `/compose.production.yaml`、Base Directory を `/` にします。
3. Domains で `web` サービスに `https://公開ドメイン:3000` を設定します。`:3000` はコンテナ内の転送先で、利用者は通常の443番でアクセスします。`api` と `postgres` にはドメインもポートも設定しません。
4. 「Connect To Predefined Network」は無効のままにします。APIは、Webが渡す送信元IPを信用します。
5. Advanced の Build にある **Build arguments** を **Managed manually in Dockerfile** にします。自動挿入のままだと、Coolify が `web` の Dockerfile の内容を `api` の Dockerfile に混ぜてしまい、ビルドが `"/package.json": not found` で失敗します（2026年12月28日に確認）。必要な `ARG` は Dockerfile と Compose に書いてあります。
6. 次の環境変数を設定してから、デプロイします。

| 変数 | 値 | 使う時点 |
| --- | --- | --- |
| `SITE_ORIGIN` | `https://公開ドメイン`（末尾の `/` とポート番号なし） | 実行時 |
| `NEXT_PUBLIC_FIREBASE_API_KEY` | Firebase の Web アプリの API キー | ビルド時と実行時 |
| `NEXT_PUBLIC_FIREBASE_AUTH_DOMAIN` | 同じく authDomain | ビルド時と実行時 |
| `NEXT_PUBLIC_FIREBASE_PROJECT_ID` | 同じくプロジェクトID。APIもこの値を使う | ビルド時と実行時 |
| `FIREBASE_WEB_API_KEY` | サーバーから Identity Toolkit API を呼べる API キー | 実行時 |
| `SERVICE_PASSWORD_64_POSTGRES` | Coolify が自動生成する。手で設定する場合は英数字だけ | 実行時 |
| `CLIENT_IP_HEADER` | 省略時は `x-real-ip`（Coolify の Traefik 向け） | 実行時 |

- `NEXT_PUBLIC_*` はビルドに埋め込むため、変更したら再ビルドします。
- `FIREBASE_WEB_API_KEY` は退会で使います。HTTPリファラーで制限したキーは、サーバーからの呼び出しに使えません。
- DBのパスワードは、DBを初期化した後に変数だけを変えても反映されません。
- Traefik の前にCDNなどを置く場合、`x-real-ip` はCDNのIPになります。`CLIENT_IP_HEADER` を見直します。

## Firebase

- Authentication で Google ログインを有効にします。
- 承認済みドメインに公開ドメインを追加します。

## ログ

APIとWebは、IPアドレスを含むアクセスログを出しません。Coolify のプロキシ（Traefik）は、トラフィック分析を有効にしたときにアクセスログを記録します。このログの削除はサイズと世代数によるもので、日数では指定できません。

- **Servers > 対象サーバー > Analytics** のトラフィック分析は、無効のままにします。
- **Servers > 対象サーバー > Proxy > Configuration** に `--accesslog` の行がないことを確認します。

アクセスログを記録する場合は、有効にする前に、30日で消える仕組みを [保存期間と自動消去](retention.md) に沿って用意します。

## デプロイ後

1. `https://公開ドメイン/ja` と `/sitemap.xml` を開き、URLが公開ドメインになっていることを確認します。
2. `/ja/account` で Google ログインし、登録、投稿、削除ができることを確認します。
3. 管理専用アカウントのUIDを、`postgres` コンテナの `psql -U i18n_oops -d i18n_oops` で登録します。SQLは [README](../../README.md#管理者の設定) にあります。
4. [実装・公開チェックリスト](../implementation/README.md) の公開環境の項目を確認します。

## バックアップ

作成しません（2026年12月28日決定）。データは Docker ボリューム `postgres-data` にだけあり、VPSの故障やボリュームの削除で失ったデータは戻せません。Coolify でリソースを削除するときは、ボリュームも消す指定に注意します。作成を始めるときは、[バックアップと復元](backup.md) に沿って設定し、プライバシーポリシーを改定します。

## 手元での確認

必須の変数をダミー値で書いたファイルを用意して、起動できます。開発用のDBと混ざらないように、プロジェクト名を指定します。

```sh
docker compose -p i18n-oops-check --env-file 変数ファイル -f compose.production.yaml up -d --build --wait
```

どのポートも公開しないため、ブラウザーで見る場合は `web` の3000番を公開する上書きファイルを追加します。
