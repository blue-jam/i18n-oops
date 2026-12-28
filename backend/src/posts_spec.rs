//! 投稿の作成・削除・タグ変更・公開読み取りの契約。何も実行しない。
//!
//! 契約の読み方は `accounts_spec.rs` と同じ。

#![allow(dead_code)]

use vstd::prelude::*;

#[allow(unused_imports)] // Some names appear only in specifications.
use crate::{
    api_policy::{MAX_TAGS_PER_POST, TextMetrics},
    db::ApiError,
    models::Post,
    state::{Data, PostRow},
};
#[cfg(verus_only)]
use crate::{
    api_policy_spec::valid_post_content_spec,
    input::{metrics_of, trim_of},
    models::{post_author_spec, post_hidden_spec, post_key_spec},
    state::{daily_count, is_member, is_public, owns},
};

verus! {

pub open spec fn alt_metrics(alts: Seq<Seq<char>>) -> Seq<TextMetrics> {
    alts.map_values(|alt: Seq<char>| metrics_of(alt, 4_096))
}

/// 本文・言語・代替テキストが投稿の制約を満たす
pub open spec fn valid_content(body: Seq<char>, language: Seq<char>, alts: Seq<Seq<char>>) -> bool {
    valid_post_content_spec(
        trim_of(body).len() == 0,
        metrics_of(body, 16_384),
        language,
        alt_metrics(alts),
    )
}

pub open spec fn all_known(data: Data, tags: Seq<u128>) -> bool {
    forall|i: int| 0 <= i < tags.len() ==> data.tags.contains_key(#[trigger] tags[i])
}

/// 投稿と、それに紐づく画像の代替テキスト・タグ・日次枠を追加した状態
pub open spec fn published(
    before: Data,
    after: Data,
    actor: Seq<char>,
    post: u128,
    body: Seq<char>,
    language: Seq<char>,
    alts: Seq<Seq<char>>,
    tags: Seq<u128>,
) -> bool {
    &&& after == Data {
        posts: before.posts.insert(post, PostRow { owner: actor, hidden: false, language, body }),
        alts: before.alts.insert(post, alts),
        post_tags: before.post_tags.insert(post, tags.to_set()),
        daily_posts: before.daily_posts.insert(actor, daily_count(before.daily_posts, actor) + 1),
        images: after.images,
        ..before
    }
    &&& images_added(before.images, after.images, post)
}

/// 既存の画像はそのままで、増える画像は指定の投稿のものだけ
pub open spec fn images_added(before: Map<u128, u128>, after: Map<u128, u128>, post: u128) -> bool {
    &&& forall|image: u128| #[trigger] after.contains_key(image)
        ==> after[image] == post || before.contains_key(image) && after[image] == before[image]
    &&& forall|image: u128| #[trigger] before.contains_key(image)
        ==> after.contains_key(image) && after[image] == before[image]
}

/// 今日の枠を1件使った状態
pub open spec fn slot_taken(data: Data, actor: Seq<char>) -> Data {
    Data {
        daily_posts: data.daily_posts.insert(actor, daily_count(data.daily_posts, actor) + 1),
        ..data
    }
}

/// 今日の枠が残っている会員だけが通る。何も変えない。
pub open spec fn check_daily_slot_contract(data: Data, actor: Seq<char>, result: Result<(), ApiError>) -> bool {
    let under_limit = 0 <= daily_count(data.daily_posts, actor) < data.daily_post_limit;
    match result {
        Ok(()) => under_limit,
        Err(ApiError::DailyLimit) => !under_limit,
        Err(error) => error == ApiError::Database,
    }
}

/// 成功時は投稿と枠1件が同時に増える。失敗時は枠も増えない。
pub open spec fn create_post_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    body: Seq<char>,
    language: Seq<char>,
    alts: Seq<Seq<char>>,
    tags: Seq<u128>,
    images: int,
    result: Result<u128, ApiError>,
) -> bool {
    let valid = valid_content(body, language, alts) && 1 <= images <= 4 && images == alts.len();
    let under_limit = 0 <= daily_count(before.daily_posts, actor) < before.daily_post_limit;
    let allowed = valid && is_member(before, actor) && under_limit && tags.len() <= MAX_TAGS_PER_POST
        && all_known(before, tags);
    match result {
        Ok(post) => allowed && !before.posts.contains_key(post)
            && published(before, after, actor, post, body, language, alts, tags),
        Err(ApiError::InvalidBody) | Err(ApiError::InvalidLanguage) | Err(ApiError::InvalidAlt)
        | Err(ApiError::InvalidFields) => !valid && after == before,
        Err(ApiError::Forbidden) => !is_member(before, actor) && after == before,
        Err(ApiError::DailyLimit) => !under_limit && after == before,
        Err(ApiError::InvalidTags) => (tags.len() > MAX_TAGS_PER_POST || !all_known(before, tags))
            && after == before,
        Err(ApiError::Database) => after == before || allowed && exists|post: u128|
            !before.posts.contains_key(post)
                && #[trigger] published(before, after, actor, post, body, language, alts, tags),
        Err(_) => false,
    }
}

/// 投稿と、画像・タグ・翻訳・通報が消えた状態。日次枠は戻らない。
/// リアクションも外部キーで消える（`react.rs` の範囲で、この状態には含まない）。
pub open spec fn erased(before: Data, after: Data, post: u128) -> bool {
    &&& after == Data {
        posts: before.posts.remove(post),
        alts: before.alts.remove(post),
        post_tags: before.post_tags.remove(post),
        translations: before.translations.remove(post),
        images: after.images,
        reports: after.reports,
        ..before
    }
    &&& forall|image: u128| #[trigger] after.images.contains_key(image)
        <==> before.images.contains_key(image) && before.images[image] != post
    &&& forall|image: u128| #[trigger] after.images.contains_key(image)
        ==> after.images[image] == before.images[image]
    &&& forall|report: u128| #[trigger] after.reports.contains_key(report)
        <==> before.reports.contains_key(report) && before.reports[report].post != post
    &&& forall|report: u128| #[trigger] after.reports.contains_key(report)
        ==> after.reports[report] == before.reports[report]
}

/// 有効な利用者が自分の投稿（非表示を含む）を消す。他人の投稿や存在しないIDは `false`。
pub open spec fn delete_post_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    post: u128,
    result: Result<bool, ApiError>,
) -> bool {
    let allowed = is_member(before, actor) && owns(before, actor, post);
    match result {
        Ok(true) => allowed && erased(before, after, post),
        Ok(false) => is_member(before, actor) && !owns(before, actor, post) && after == before,
        Err(ApiError::Forbidden) => !is_member(before, actor) && after == before,
        Err(ApiError::Database) => after == before || allowed && erased(before, after, post),
        Err(_) => false,
    }
}

/// 有効な利用者が自分の公開中の投稿のタグだけを置き換える。
pub open spec fn set_post_tags_contract(
    before: Data,
    after: Data,
    actor: Seq<char>,
    post: u128,
    tags: Seq<u128>,
    result: Result<bool, ApiError>,
) -> bool {
    let changeable = owns(before, actor, post) && is_public(before, post);
    let valid_tags = tags.len() <= MAX_TAGS_PER_POST && all_known(before, tags);
    let allowed = is_member(before, actor) && changeable && valid_tags;
    let next = Data { post_tags: before.post_tags.insert(post, tags.to_set()), ..before };
    match result {
        Ok(true) => allowed && after == next,
        Ok(false) => is_member(before, actor) && !changeable && after == before,
        Err(ApiError::Forbidden) => !is_member(before, actor) && after == before,
        Err(ApiError::InvalidTags) => is_member(before, actor) && changeable && !valid_tags && after == before,
        Err(ApiError::Database) => after == before || allowed && after == next,
        Err(_) => false,
    }
}

/// 自分の非表示投稿の一覧は、有効な利用者だけが読める。
pub open spec fn hidden_posts_contract(data: Data, actor: Seq<char>, result: Result<Vec<Post>, ApiError>) -> bool {
    match result {
        Ok(_) => is_member(data, actor),
        Err(ApiError::Forbidden) => !is_member(data, actor),
        Err(error) => error == ApiError::Database,
    }
}

/// 非表示の投稿は返さない。
pub open spec fn public_post_contract(result: Result<Option<Post>, ApiError>) -> bool {
    result matches Ok(Some(post)) ==> !post_hidden_spec(&post)
}

/// 画像は、指定できる種類で、公開中の投稿に属するものだけを返す。
pub open spec fn public_image_contract(
    data: Data,
    image: u128,
    variant: Seq<char>,
    result: Result<Option<Vec<u8>>, ApiError>,
) -> bool {
    result matches Ok(Some(_)) ==> {
        &&& variant == "thumb.jpg"@ || variant == "full.jpg"@
        &&& data.images.contains_key(image)
        &&& is_public(data, data.images[image])
    }
}

/// 一覧の並びで `newer` が `older` より厳密に前にある
pub open spec fn precedes(newer: (i64, i128, u128), older: (i64, i128, u128)) -> bool {
    newer.0 > older.0 || newer.0 == older.0 && (newer.1 > older.1
        || newer.1 == older.1 && newer.2 > older.2)
}

/// 公開一覧の1ページ: 12件まで、非表示なし、投稿者の絞り込みどおりで、カーソルより後の順に並ぶ。
pub open spec fn page_contract(
    author: Option<Seq<char>>,
    cursor: Option<(i64, i128, u128)>,
    result: Result<(Vec<Post>, bool), ApiError>,
) -> bool {
    result matches Ok((items, _)) ==> {
        &&& items@.len() <= 12
        &&& forall|i: int| 0 <= i < items@.len() ==> !post_hidden_spec(&#[trigger] items@[i])
        &&& author matches Some(author) ==> forall|i: int| 0 <= i < items@.len()
            ==> post_author_spec(&#[trigger] items@[i]) == Some(author)
        &&& forall|i: int| 0 < i < items@.len()
            ==> precedes(post_key_spec(&items@[i - 1]), #[trigger] post_key_spec(&items@[i]))
        &&& cursor matches Some(cursor) ==> items@.len() > 0 ==> precedes(cursor, post_key_spec(&items@[0]))
    }
}

} // verus!
