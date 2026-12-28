# APIで守る性質

現行のGraphQL 28操作と、バックエンドのHTTP 4経路を対象にします。ブラウザが使う同一オリジンの `/api` は、対応するHTTP行に記載します。公開前のレビューでは、操作できる人、成功時の結果、拒否や再試行時の扱いを確認できます。

## 共通ルール

- **利用者・管理者**は、認証済みで、該当するロールが現在有効なアカウントです。無効化は次のリクエストから反映されます。書き込みでは、有効なロールの確認に使った行ロックをコミットまで保持します。例外は退会で、無効化された利用者も自分のデータを削除できます。
- **本人の操作**には、ログイン中のUIDと保存済みの所有者UIDを使います。公開ユーザーIDはプロフィール参照用です。
- **失敗した書き込み**は、そのトランザクションでの変更を残しません。退会は、アプリ内データの削除をコミットしたあと、別のサービスでFirebaseアカウントを削除する二段階の操作です。
- **公開中の投稿**は、存在し、非表示になっていない投稿です。公開一覧、個別表示、画像取得でこの条件を使います。既存の試作投稿など、公開プロフィールを持たない投稿の投稿者情報は空になります。

## GraphQLの読み取り

| API | 守る性質 | Verusで確認する契約 |
| --- | --- | --- |
| `posts` | 誰でも公開中の投稿を取得できる。指定された投稿者だけに絞り込める。新着順に、同時刻は投稿IDの降順で返す。1ページは12件までで、続きがあるときだけ末尾のカーソルを返す。不正なカーソルは拒否する。選択タグはAND条件。人気順はリアクションによる加点を加えたキーを使う。複雑度の12件分の加算は投稿の選択項目に適用する。 | [`page_contract`](../../backend/src/posts_spec.rs)。非表示なし、投稿者の絞り込み、12件まで、ページ内の順序とカーソル境界。タグ条件と人気順の点数はSQLの結合テストで確認する。 |
| `post` | 誰でも公開中の投稿をIDで取得できる。非表示・削除済み・存在しないIDには `null` を返す。画像は投稿内の順序で返す。 | [`public_post_contract`](../../backend/src/posts_spec.rs)。非表示の投稿を返さない。 |
| `hiddenPosts` | 有効な利用者だけが、自分の非表示になった投稿を新しい順に最大30件取得できる。他人の投稿と公開中の投稿は含まない。 | [`hidden_posts_contract`](../../backend/src/posts_spec.rs)。有効な利用者だけが読める。所有者と非表示の絞り込みはSQLの仮定で、結合テストで確認する。 |
| `account` | 未ログインなら `null` を返す。ログイン済みなら自分のUIDの状態を返し、現在有効な利用者の場合だけプロフィールと既定の投稿言語を含める。管理者・無効化済み・退会済み・未登録は状態を区別する。 | [`account_contract`](../../backend/src/accounts_spec.rs)。 |
| `profile` | 誰でも、形式が正しいユーザーIDから公開表示名とユーザーIDを取得できる。大文字・小文字を区別しない。形式不正または対象が存在しないときは `null` を返す。 | [`profile_contract`](../../backend/src/accounts_spec.rs)。 |
| `tags` | 誰でも基本タグのIDと日英の名前を取得できる。英語名順で最大100件を返す。 | 契約なし。判断はSQLだけにあるため、公開範囲・件数・並び順は結合テストで確認する。 |
| `reports` | 有効な管理者だけが、公開中の投稿への未対応の通報を古い順に最大30件取得できる。 | [`reports_contract`](../../backend/src/moderation_spec.rs)。 |
| `inquiries` | 有効な管理者だけが、未対応の問い合わせと返信先を古い順に最大30件取得できる。 | [`inquiries_contract`](../../backend/src/moderation_spec.rs)。 |
| `reactions` | 公開中の投稿について種類別件数と、認証済みなら本人の付与状態を返す。ゼロ件の種類は省略する。 | 契約なし。判断はSQLだけにあるため、公開範囲・集計・本人フラグは結合テストで確認する。 |
| `tagRequests` | 有効な管理者だけが未処理のタグ申請を古い順に最大30件取得できる。 | [`tag_requests_contract`](../../backend/src/community_spec.rs)。認可まで。 |
| `translations` | 公開中の投稿の翻訳状態と公開済みの訳文を、ログイン不要で返す。 | 契約なし。判断はSQLだけにあるため、公開範囲と訳文の取得は結合テストで確認する。 |
| `pendingTranslations` | 有効な管理者だけが公開中の投稿の未処理依頼を古い順に最大20件取得できる。 | [`pending_translations_contract`](../../backend/src/translations_spec.rs)。認可まで。 |

## GraphQLの書き込み

| API | 守る性質 | Verusで確認する契約 |
| --- | --- | --- |
| `register` | ログイン済みでロールも退会記録もないUIDに、利用者ロールとプロフィールを同時に作る。ユーザーIDは小文字で保存し、3〜20文字、両端は英数字、途中は英数字・`_`・`-`を受け付ける。予約語と重複IDを拒否する。表示名は空白を除いて1〜50書記素、最大512バイト。改行、制御文字、双方向制御文字と、不可視文字だけの名前は拒否する。IDの競合でプロフィールを作れなかった場合は、作成途中のロールも残らない。 | [`register_contract`](../../backend/src/accounts_spec.rs) |
| `updateProfile` | 利用者が自分の表示名と既定の投稿言語を変更できる。ユーザーIDは維持する。表示名は登録時と同じ制約を使い、既定言語には日本語・英語・未設定を受け付ける。 | [`update_profile_contract`](../../backend/src/accounts_spec.rs) |
| `withdraw` | 5分以内に再認証した利用者本人が（無効化されていても）、自分のプロフィール・投稿・画像など関連データを削除できる。Firebase側の削除が保留中なら、再試行はFirebase側から続ける。通報は、本人との紐付けを外して保存期間まで残す。完了済みの再試行は成功を返す。退会記録が残る間は同じUIDでの再登録を拒否する。 | 操作全体を検証する（下の「`withdraw`」）。 |
| `deletePost` | 有効な利用者は自分の投稿を削除できる。自分が所有する非表示投稿も対象になる。画像とタグの関連付けも削除し、日次投稿枠は戻らない。他人の投稿や存在しないIDには `false` を返す。 | [`delete_post_contract`](../../backend/src/posts_spec.rs)。連鎖削除は仮定で、結合テストで確認する。 |
| `setPostTags` | 有効な利用者は、自分の公開中の投稿のタグだけを置き換えられる。リクエストのタグは10件まで。重複は1件にまとめ、空の配列はタグをすべて外す。未知のタグがあれば以前のタグを保持する。本文・画像・所有者は維持する。 | [`set_post_tags_contract`](../../backend/src/posts_spec.rs) |
| `reportPost` | 有効な利用者は公開中の投稿を通報できる。理由は空白を除いて1〜500書記素、最大4,096バイト。同じ利用者が同じ投稿を再通報しても、記録が残る間は1件として扱い、最初の理由を維持する。対象が非表示または不在なら `false` を返す。新しい通報は1人1日10件（UTC）まで。 | [`report_post_contract`](../../backend/src/moderation_spec.rs) |
| `hidePost` | 有効な管理者は公開中の投稿を非表示にできる。非表示、対象投稿への未対応通報の終了、操作者と対象の監査記録を同時に保存する。再実行では `false` を返し、監査記録は増えない。 | [`hide_post_contract`](../../backend/src/moderation_spec.rs) |
| `dismissReport` | 有効な管理者は未対応の通報を確認済みにできる。対象投稿の公開状態は維持し、監査記録を1件残す。確認済みまたは不在なら `false` を返す。 | [`dismiss_report_contract`](../../backend/src/moderation_spec.rs) |
| `saveTag` | 有効な管理者は基本タグを作成・改名できる。日英それぞれ空白を除いて1〜50書記素、最大256バイト。同じ言語の同名タグは拒否する。100件に達したら新規作成を拒否し、既存タグの改名は引き続き受け付ける。改名でタグIDと投稿との関連は維持する。 | [`save_tag_contract`](../../backend/src/moderation_spec.rs) |
| `sendInquiry` | 未ログインでも送信できる。メールアドレスを形式検査し、最大254バイトとする。本文は空白を除いて1〜2,000書記素、最大8,192バイト。1つのHTTPリクエストで送れる問い合わせは1件。送信元IP（IPv6は/48単位）が分かる場合は、同じ送信元から過去1時間に5件を超えて受け付けない。送信元の記録はバックエンドのメモリだけに置き、再起動で消える。受付判定の時点で、過去1時間の記録が60件あれば拒否する。確認済みの記録も件数に含める。 | [`send_inquiry_contract`](../../backend/src/moderation_spec.rs)。送信元ごとの上限と1リクエスト1件の制限は契約の外で、`can_accept_from_source` の検証と結合テストで確認する。 |
| `closeInquiry` | 有効な管理者は未対応の問い合わせを確認済みにできる。返信先と本文は維持する。確認済みになった問い合わせは未対応一覧から外し、再実行では `false` を返す。 | [`close_inquiry_contract`](../../backend/src/moderation_spec.rs) |
| `react` | 有効な利用者だけが公開中の投稿に種類別に付与・取り消しができる。同じ指定の再送で件数は増えない。投稿削除・利用者の退会時に関連行を削除する。 | 操作全体を検証する（下の「`react`」）。一意制約と連鎖削除は結合テストで確認する。 |
| `requestTag` | 有効な利用者だけが、名称・分類・理由を指定して申請できる。1人の未処理の申請は5件までで、同時に送信しても超えない。承認・統合・却下されると次を申請できる。 | [`request_tag_contract`](../../backend/src/community_spec.rs)。同時送信は利用者ごとのロックの仮定で、結合テストで確認する。 |
| `reviewTag` | 有効な管理者だけが未処理の申請を承認・統合・却下できる。同時処理では1件だけ確定する。承認時は分類を引き継ぎ、既存のタグ上限と日英名称の制約を適用する。 | [`review_tag_contract`](../../backend/src/community_spec.rs)。 |
| `requestTranslation` | 有効な利用者だけが公開中の投稿の別言語への翻訳を依頼できる。保留中や公開済みなら枠を消費せず成功を返す。失敗後の再依頼は新規受付と同じ上限を適用する。1人が依頼した未処理は5件まで（依頼者の記録は処理が終わると消す）。 | [`request_translation_contract`](../../backend/src/translations_spec.rs) |
| `finishTranslation` | 有効な管理者だけが公開中の投稿の保留中翻訳を公開、または失敗として記録できる。本文と画像の並びに対応する代替テキストを検査する。原文や公開済み翻訳は変更しない。投稿の削除と同じ行ロックを使い、削除済み投稿には結果を残さない。 | [`finish_translation_contract`](../../backend/src/translations_spec.rs)。公開済みの訳文を書き換えないこと、削除した投稿に結果を残さないことも契約から導く。SQLの競合は結合テストで確認する。 |

## 操作全体の契約

書き込みと、Rust側に判断がある読み取りは、本番で実行する処理順序そのものに事前・事後条件を付けています。認可、所有権、状態の確認を処理から外すと検証が失敗します。

### `react` と `withdraw` 以外

`backend/src/` の `*_spec.rs` に、操作ごとの契約を1つ置きます。書き込みの契約は、呼び出し前の状態と入力から、戻り値ごとに呼び出し後の状態を決めます。

| 戻り値 | 呼び出し後のコミット済みの内容 |
| --- | --- |
| 成功（`true` や作成した値） | 認可と事前条件が成り立ち、指定した変更だけが反映される |
| 偽（`false`） | 対象がなく、何も変わらない |
| 拒否（`forbidden` や入力のエラー） | その理由が成り立ち、何も変わらない |
| 失敗（`database_unavailable`） | 何も変わらないか、成功時の変更がすべて反映される（コミットの応答が失われた場合） |

投稿（`POST /posts`）は `create_post_contract`、画像配信は `public_image_contract` です。状態の定義は [state.rs](../../backend/src/state.rs) にあります。

信頼する仮定は、SQLを呼ぶ関数の `ensures` です。関数ごとの `// TRUSTED:` に理由を書き、結合テストで確認します。あわせて次を仮定します。

- 行ロックとアドバイザリロックで読んだ事実はコミットまで変わらず、コミットしないトランザクションは破棄される。
- `false` や拒否を返す経路ではコミットしない。読み取りは、呼び出し中に状態が変わらないものとして述べる。
- 所有者の絞り込み、公開中の行の選択、外部キーの連鎖削除、一意制約は、SQLとマイグレーションが仮定どおりに動く。
- 行の型は [backend/rows](../../backend/rows/src/lib.rs) に置き、検証側は中身を読まない。画面に返す項目の内容は契約の対象外。

`react` の状態（リアクション）と `withdraw` の状態は別に定義しているため、投稿の削除でリアクションも消えることは、この契約では述べません。HTTPとGraphQLの層（引数の受け渡し、アップロードの読み取り、画像の変換）も対象外です。

### `react`

[react_spec.rs](../../backend/src/react_spec.rs) に状態、定理、信頼する仮定をまとめています。[react.rs](../../backend/src/react.rs) の `ensures` は、本番コードが満たす定理の名前を並べます。

| 定理 | 内容 |
| --- | --- |
| `non_member_changes_nothing` | 有効な利用者でなければ、何も変わらず、成功もしない |
| `unpublished_post_changes_nothing` | 投稿が公開中でなければ、何も変わらず、成功もしない |
| `forbidden_means_non_member` | `Forbidden` は、有効な利用者でないときだけ |
| `not_found_means_unpublished` | `Ok(false)` は、投稿が公開中でないときだけ |
| `success_is_authorized_and_committed` | 成功は利用者と公開中の投稿のときだけで、コミット済み |
| `success_adds_the_reaction` | 付与の成功で、指定の1件だけが加わる |
| `success_removes_the_reaction` | 取り消しの成功で、指定の1件だけがなくなる |
| `success_keeps_roles_and_posts` | 成功しても、ロールと公開状態は変わらない |

定理から、同じ指定で2回成功しても2回目はリアクションを変えないこと（`repeating_changes_nothing`）も導きます。

信頼する仮定（`assumed_*` の4つ）はSQLを呼ぶ関数についてのもので、結合テストで確認します。行ロックで読んだ事実がコミットまで変わらないこと、コミットしないトランザクションは破棄されることも仮定します。定理が扱わないのは、データベースの失敗時の細部、失敗がなければ必ず成功すること、コミットの応答が失われた場合の結果です。HTTPとGraphQLの層も対象外です。

### `withdraw`

[withdraw_spec.rs](../../backend/src/withdraw_spec.rs) と [withdraw.rs](../../backend/src/withdraw.rs) を同じ構成にしています。データベースの定理はコミット済みの内容について述べ、DBやFirebaseの失敗時も成り立ちます。

| 定理 | 内容 |
| --- | --- |
| `stale_authentication_changes_nothing` | 5分以内の再認証がなければ、何も変わらない |
| `unconfigured_deletion_changes_nothing` | Firebaseの削除が未設定なら、何も変わらない |
| `non_member_identity_changes_nothing` | 利用者以外は退会できない |
| `unknown_account_changes_nothing` | 登録も退会記録もないUIDでは、何も変わらない |
| `member_data_is_erased_all_or_nothing` | 本人のデータは全部消えるか、まったく変わらない。無効化された利用者も対象 |
| `other_people_are_unaffected` | 他人の投稿、記録、Firebaseアカウントは変わらない |
| `firebase_is_deleted_only_after_local_data` | Firebaseを消すのは、アプリ内の削除と退会記録の後 |
| `success_is_recorded` | 成功時は、本人がアプリになく、完了の記録がある |
| `success_deletes_the_firebase_account` | 未完了の状態から成功したら、Firebaseアカウントは消えている |
| `finished_withdrawal_changes_nothing` | 完了済みの退会を呼び直しても、何も変わらない |
| `pending_deletion_can_be_retried` | Firebaseの削除が保留なら、再試行できる状態が残る |

信頼する仮定（`assumed_*`）には、SQLと外部キーの連鎖削除が本人のものだけを消すことが含まれます。結合テストが退会前後の各テーブルを確認します。渡すトークンと認証時刻が本人のものであること、アカウントのロックで本人の行が変わらないことも仮定します。途中でプロセスが停止した場合は定理の対象外ですが、Firebaseの削除を呼ぶには、コミット済みの削除と退会記録が呼び出し条件になります。

## HTTP

| API | 守る性質 | 検証箇所 |
| --- | --- | --- |
| `GET /health` | プロセスが要求に応答できるとき、本文なしの `204` を返す。DBの稼働判定は別の運用チェックで扱う。 | HTTP契約を結合テストで確認する。 |
| `POST /graphql` | 認証済みのリクエストだけに利用者情報を渡す。公開操作は未ログインでも使える。JSON本文は128 KiBまで、クエリの深さは8、複雑度は200まで。1つの操作のルートフィールドは5個まで、そのうち `posts` は1個まで（別名とフラグメントも数える）。ブラウザは `POST /api/graphql` を使う。 | 操作ごとの業務判断は上の表、認証・転送・上限はHTTP境界として確認する。 |
| `POST /posts` | 有効な利用者だけが、日次上限内で投稿できる。上限に達した利用者は画像を処理する前に拒否する。同じ利用者のアップロードは同時に1件で、失敗が1時間に10件になると受け付けない（回数はバックエンドのメモリだけに置き、再起動で消える）。UTC日付とUIDごとに成功した投稿を1件数え、失敗時は枠を戻す。JPEG・PNG・WebPを1〜4枚、1枚10,000,000バイトまで受け付ける。本文は1〜1,000書記素、最大16,384バイト。代替テキストは画像ごとに1欄あり、空欄可、最大500書記素・4,096バイト。画像とタグを含めて保存に成功したときだけ `201` を返す。ブラウザは `POST /api/posts` を使う。 | [`create_post_contract`・`check_daily_slot_contract`](../../backend/src/posts_spec.rs)、`can_attempt_upload`、`required_role`、`has_enabled_role`、`next_daily_count`、`image_fields_complete`、`upload_chunk_fits`、`image_dimensions_allowed`、`text_within_limits`、`supported_language`、`tag_selection_allowed` |
| `GET /images/{id}/{variant}` | 公開中の投稿に属する画像の `full.jpg` または `thumb.jpg` を、キャッシュ禁止のJPEGとして返す。存在しない画像・非公開の画像・未対応の種類は取得を拒否する。ブラウザは `GET /api/images/{id}/{variant}` を使う。 | [`public_image_contract`](../../backend/src/posts_spec.rs)、`image_variant`、`public_post_visible`。配信ヘッダーと実データは結合テストで確認する。 |

## 証明と結合テストの境界

- [本番の業務判断](../../backend/src/api_policy.rs) はSQL、HTTP、Firebaseから独立したRustの関数です。Verusは、入力に対して表の業務ルールどおりに判定することを確認します。通常のCargoビルドは同じ関数本体を実行します。
- [GraphQLリゾルバ](../../backend/src/graphql.rs) は引数と認証情報を検証対象のライブラリへ渡します。ライブラリの操作が業務判断と処理順序を組み合わせ、[SQL](../../backend/src/store) がデータ取得、永続化、行ロックを担当します。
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
