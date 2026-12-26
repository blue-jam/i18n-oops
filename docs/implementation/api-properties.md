# R1 APIで守る性質

現行のGraphQL 18操作と、バックエンドのHTTP 4経路を対象にします。ブラウザが使う同一オリジンの `/api` は、対応するHTTP行に記載します。公開前のレビューでは、操作できる人、成功時の結果、拒否や再試行時の扱いを確認できます。

## 共通ルール

- **利用者・管理者**は、認証済みで、該当するロールが現在有効なアカウントです。無効化は次のリクエストから反映されます。書き込みでは、有効なロールの確認に使った行ロックをコミットまで保持します。
- **本人の操作**には、ログイン中のUIDと保存済みの所有者UIDを使います。公開ユーザーIDはプロフィール参照用です。
- **失敗した書き込み**は、そのトランザクションでの変更を残しません。退会は、アプリ内データの削除をコミットしたあと、別のサービスでFirebaseアカウントを削除する二段階の操作です。
- **公開中の投稿**は、存在し、非表示になっていない投稿です。公開一覧、個別表示、画像取得でこの条件を使います。既存の試作投稿など、公開プロフィールを持たない投稿の投稿者情報は空になります。

## GraphQLの読み取り

| API | 守る性質 | Verusで確認する業務判断 |
| --- | --- | --- |
| `posts` | 誰でも公開中の投稿を取得できる。指定された投稿者だけに絞り込める。新着順に、同時刻は投稿IDの降順で返す。1ページは12件までで、続きがあるときだけ末尾のカーソルを返す。不正なカーソルは拒否する。複雑度の12件分の加算は投稿の選択項目に適用する。 | `listed_post_visible`、`page_size`、`timeline_key_precedes`（日時・IDの厳密な降順とカーソル境界の比較）。SQLの取得順・投稿者抽出・ページ間の連続性は結合テストで確認する。 |
| `post` | 誰でも公開中の投稿をIDで取得できる。非表示・削除済み・存在しないIDには `null` を返す。画像は投稿内の順序で返す。 | `public_post_visible` |
| `account` | 未ログインなら `null` を返す。ログイン済みなら自分のUIDの状態を返し、現在有効な利用者の場合だけプロフィールと既定の投稿言語を含める。管理者・無効化済み・退会済み・未登録は状態を区別する。 | `account_status` |
| `profile` | 誰でも、形式が正しいユーザーIDから公開表示名とユーザーIDを取得できる。大文字・小文字を区別しない。形式不正または対象が存在しないときは `null` を返す。 | `valid_user_id` |
| `tags` | 誰でも基本タグのIDと日英の名前を取得できる。英語名順で最大100件を返す。 | 最大100件の登録判断を `can_add_basic_tag` で確認する。一覧の公開範囲と並び順は結合テストの対象。 |
| `reports` | 有効な管理者だけが、公開中の投稿への未対応の通報を古い順に最大30件取得できる。 | `required_role`、`has_enabled_role`、`pending_review` |
| `inquiries` | 有効な管理者だけが、未対応の問い合わせと返信先を古い順に最大30件取得できる。 | `required_role`、`has_enabled_role`、`pending_review` |

## GraphQLの書き込み

| API | 守る性質 | Verusで確認する業務判断 |
| --- | --- | --- |
| `register` | ログイン済みでロールも退会記録もないUIDに、利用者ロールとプロフィールを同時に作る。ユーザーIDは小文字で保存し、3〜20文字、両端は英数字、途中は英数字・`_`・`-`を受け付ける。予約語と重複IDを拒否する。表示名は空白を除いて1〜50書記素、最大512バイト。IDの競合でプロフィールを作れなかった場合は、作成途中のロールも残らない。 | `can_register`、`valid_user_id`、`reserved_user_id`、`text_within_limits` |
| `updateProfile` | 利用者が自分の表示名と既定の投稿言語を変更できる。ユーザーIDは維持する。表示名は登録時と同じ制約を使い、既定言語には日本語・英語・未設定を受け付ける。 | `required_role`、`has_enabled_role`、`text_within_limits`、`supported_language` |
| `withdraw` | 5分以内に再認証した利用者本人が、自分のプロフィール・投稿・画像など関連データを削除できる。Firebase側の削除が保留中なら、再試行はFirebase側から続ける。完了済みの再試行は成功を返す。退会記録が残る間は同じUIDでの再登録を拒否する。 | `recent_authentication`、`withdrawal_action`、`can_register` |
| `deletePost` | 有効な利用者は自分の投稿を削除できる。自分が所有する非表示投稿も対象になる。画像とタグの関連付けも削除し、日次投稿枠は戻らない。他人の投稿や存在しないIDには `false` を返す。 | `required_role`、`has_enabled_role`、`owner_can_change_post` |
| `setPostTags` | 有効な利用者は、自分の公開中の投稿のタグだけを置き換えられる。リクエストのタグは10件まで。重複は1件にまとめ、空の配列はタグをすべて外す。未知のタグがあれば以前のタグを保持する。本文・画像・所有者は維持する。 | `required_role`、`has_enabled_role`、`owner_can_change_post`、`tag_selection_allowed` |
| `reportPost` | 有効な利用者は公開中の投稿を通報できる。理由は空白を除いて1〜500書記素、最大4,096バイト。同じ利用者が同じ投稿を再通報しても、記録が残る間は1件として扱い、最初の理由を維持する。対象が非表示または不在なら `false` を返す。 | `required_role`、`has_enabled_role`、`public_post_visible`、`text_within_limits` |
| `hidePost` | 有効な管理者は公開中の投稿を非表示にできる。非表示、対象投稿への未対応通報の終了、操作者と対象の監査記録を同時に保存する。再実行では `false` を返し、監査記録は増えない。 | `required_role`、`has_enabled_role`、`public_post_visible` |
| `dismissReport` | 有効な管理者は未対応の通報を確認済みにできる。対象投稿の公開状態は維持し、監査記録を1件残す。確認済みまたは不在なら `false` を返す。 | `required_role`、`has_enabled_role`、`pending_review` |
| `saveTag` | 有効な管理者は基本タグを作成・改名できる。日英それぞれ空白を除いて1〜50書記素、最大256バイト。同じ言語の同名タグは拒否する。100件に達したら新規作成を拒否し、既存タグの改名は引き続き受け付ける。改名でタグIDと投稿との関連は維持する。 | `required_role`、`has_enabled_role`、`text_within_limits`、`can_add_basic_tag` |
| `sendInquiry` | 未ログインでも送信できる。メールアドレスを形式検査し、最大254バイトとする。本文は空白を除いて1〜2,000書記素、最大8,192バイト。受付判定の時点で、過去1時間の記録が60件あれば拒否する。確認済みの記録も件数に含める。 | `inquiry_address_allowed`、`text_within_limits`、`can_accept_inquiry` |
| `closeInquiry` | 有効な管理者は未対応の問い合わせを確認済みにできる。返信先と本文は維持する。確認済みになった問い合わせは未対応一覧から外し、再実行では `false` を返す。 | `required_role`、`has_enabled_role`、`pending_review` |

## HTTP

| API | 守る性質 | 検証箇所 |
| --- | --- | --- |
| `GET /health` | プロセスが要求に応答できるとき、本文なしの `204` を返す。DBの稼働判定は別の運用チェックで扱う。 | HTTP契約を結合テストで確認する。 |
| `POST /graphql` | 認証済みのリクエストだけに利用者情報を渡す。公開操作は未ログインでも使える。JSON本文は16,384バイトまで、クエリの深さは8、複雑度は200まで。ブラウザは `POST /api/graphql` を使う。 | 操作ごとの業務判断は上の表、認証・転送・上限はHTTP境界として確認する。 |
| `POST /posts` | 有効な利用者だけが、日次上限内で投稿できる。UTC日付とUIDごとに成功した投稿を1件数え、失敗時は枠を戻す。JPEG・PNG・WebPを1〜4枚、1枚10,000,000バイトまで受け付ける。本文は1〜1,000書記素、最大16,384バイト。代替テキストは画像ごとに1欄あり、空欄可、最大500書記素・4,096バイト。画像とタグを含めて保存に成功したときだけ `201` を返す。ブラウザは `POST /api/posts` を使う。 | `required_role`、`has_enabled_role`、`next_daily_count`、`image_fields_complete`、`upload_chunk_fits`、`image_dimensions_allowed`、`text_within_limits`、`supported_language`、`tag_selection_allowed` |
| `GET /images/{id}/{variant}` | 公開中の投稿に属する画像の `full.jpg` または `thumb.jpg` を、キャッシュ禁止のJPEGとして返す。存在しない画像・非公開の画像・未対応の種類は取得を拒否する。ブラウザは `GET /api/images/{id}/{variant}` を使う。 | `image_variant`、`public_post_visible`。配信ヘッダーと実データは結合テストで確認する。 |

## 証明と結合テストの境界

- [本番の業務判断](../../backend/src/api_policy.rs) はSQL、HTTP、Firebaseから独立したRustの関数です。Verusは、入力に対して表の業務ルールどおりに判定することを確認します。通常のCargoビルドは同じ関数本体を実行します。
- [GraphQLリゾルバ](../../backend/src/graphql.rs) は引数と認証情報をサービスへ渡します。アカウント、投稿、モデレーションの各サービスが、業務判断と処理順序を組み合わせます。[SQLアダプター](../../backend/src/store) はデータ取得、永続化、行ロックを担当します。
- [HTTP・DB結合テスト](../../scripts/smoke.mjs) は、スキーマ上の操作が本番コードを通ること、権限変更、行の選択、保存結果、ロールバック、監査記録、並行した上限判定を確認します。SQLの原子性はPostgreSQLのトランザクションに依存します。
- JWT検証・退会時の外部削除、Unicode分割と画像コーデックは各サービスまたはライブラリの境界です。実際のGoogleログインとFirebase側の退会処理は公開前の実機確認に含めます。

CIは PDD Kit 0.0.18 が固定する Verus と Rust を入れ、コミット済みのトラストゲートで検証します。ゲートは契約の検証に加え、`// TRUSTED:` の理由、ビルドと検証側のマクロ展開の一致、SPOTの証明、反証テストの失敗を確認します。

```sh
eval "$(pdd-kit tool env)"
node .github/pdd-kit/trust-gate.mjs verus --crate backend
```

本番の業務判断のうち、次も `api_policy.rs` で検証します（結合テストは接続と保存結果を確認します）。

| 判断 | 関数 |
| --- | --- |
| ユーザーIDの小文字化・予約語拒否 | `normalize_user_id`、`registration_user_id` |
| タグIDの重複除去・整列・10件上限・全件保存の確認 | `normalize_tag_ids`、`all_tags_persisted` |
| 投稿本文・言語・代替テキストの検査 | `validate_post_content` |
| 問い合わせ返信先の構造検査 | `valid_inquiry_address` |
| ページカーソルの分割 | `cursor_split_index` |
| 通報・非表示・確認の状態判定 | `can_moderate_visible_post`、`can_complete_review` |
| 基本タグ保存の判定 | `decide_tag_save` |
| アップロードの欄ごとの上限 | `next_upload_field` |
| Firebaseトークンのクレーム・証明書キャッシュ期限 | `firebase_claims_allowed`、`certificate_cache_ttl` |
| 画像の縮小判定・透過合成 | `image_needs_downscale`、`composite_on_white` |
