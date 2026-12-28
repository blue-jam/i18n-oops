//! 契約が使うデータベースの状態。`react` と `withdraw` 以外の操作が共有する。何も実行しない。

// The ghost types exist in normal builds but only the verifier constructs them.
#![allow(dead_code)]

use vstd::prelude::*;

verus! {

pub ghost struct ProfileRow {
    pub user_id: Seq<char>,
    pub display_name: Seq<char>,
    pub language: Option<Seq<char>>,
}

pub ghost struct PostRow {
    pub owner: Seq<char>,
    pub hidden: bool,
    pub language: Seq<char>,
    pub body: Seq<char>,
}

pub ghost struct TagRow {
    pub ja: Seq<char>,
    pub en: Seq<char>,
    pub category: Seq<char>,
}

pub ghost struct ReportRow {
    pub post: u128,
    pub reporter: Option<Seq<char>>,
    pub reason: Seq<char>,
    pub reviewed: bool,
}

pub ghost struct InquiryRow {
    pub reply_to: Seq<char>,
    pub body: Seq<char>,
    pub reviewed: bool,
}

pub ghost struct TagRequestRow {
    pub member: Option<Seq<char>>,
    pub name: Seq<char>,
    pub category: Seq<char>,
    pub reason: Seq<char>,
    /// 未処理なら `None`
    pub resolution: Option<Seq<char>>,
    pub tag: Option<u128>,
}

pub ghost struct TranslationRow {
    pub status: Seq<char>,
    pub body: Option<Seq<char>>,
    pub alts: Option<Seq<Seq<char>>>,
    pub machine: Option<bool>,
    /// 保留中の依頼をした利用者
    pub requester: Option<Seq<char>>,
}

/// 操作が読み書きする内容。日付のある件数は「今日」の分。
pub ghost struct Data {
    /// UID → (区分, 有効)
    pub identities: Map<Seq<char>, (Seq<char>, bool)>,
    pub profiles: Map<Seq<char>, ProfileRow>,
    /// 退会記録のある UID
    pub withdrawals: Set<Seq<char>>,
    pub posts: Map<u128, PostRow>,
    /// 画像 → 投稿
    pub images: Map<u128, u128>,
    /// 投稿 → 画像の並び順の代替テキスト
    pub alts: Map<u128, Seq<Seq<char>>>,
    /// 投稿 → タグ
    pub post_tags: Map<u128, Set<u128>>,
    /// 投稿 → 言語 → 翻訳
    pub translations: Map<u128, Map<Seq<char>, TranslationRow>>,
    pub tags: Map<u128, TagRow>,
    pub reports: Map<u128, ReportRow>,
    /// 監査記録: (操作者, 投稿, 操作)
    pub actions: Seq<(Seq<char>, u128, Seq<char>)>,
    pub inquiries: Map<u128, InquiryRow>,
    /// 過去1時間の問い合わせ件数
    pub recent_inquiries: int,
    pub tag_requests: Map<u128, TagRequestRow>,
    pub daily_posts: Map<Seq<char>, int>,
    pub daily_translations: Map<Seq<char>, int>,
    pub daily_reports: Map<Seq<char>, int>,
    /// 公開中の投稿にある保留中の翻訳の件数
    pub pending_translations: int,
    pub daily_post_limit: int,
    pub daily_translation_limit: int,
    pub pending_translation_limit: int,
    pub daily_report_limit: int,
    pub member_pending_translation_limit: int,
}

pub ghost struct World {
    /// コミット済みの内容
    pub db: Data,
    /// トランザクションから見える内容
    pub pending: Data,
}

/// 指定の区分で有効なアカウント
pub open spec fn has_role(data: Data, uid: Seq<char>, kind: Seq<char>) -> bool {
    data.identities.contains_key(uid) && data.identities[uid] == (kind, true)
}

pub open spec fn is_member(data: Data, uid: Seq<char>) -> bool {
    has_role(data, uid, "member"@)
}

pub open spec fn is_admin(data: Data, uid: Seq<char>) -> bool {
    has_role(data, uid, "admin"@)
}

/// 公開中の投稿
pub open spec fn is_public(data: Data, post: u128) -> bool {
    data.posts.contains_key(post) && !data.posts[post].hidden
}

pub open spec fn owns(data: Data, uid: Seq<char>, post: u128) -> bool {
    data.posts.contains_key(post) && data.posts[post].owner == uid
}

pub open spec fn daily_count(counts: Map<Seq<char>, int>, uid: Seq<char>) -> int {
    if counts.contains_key(uid) { counts[uid] } else { 0 }
}

pub open spec fn translation(data: Data, post: u128, language: Seq<char>) -> Option<TranslationRow> {
    if data.translations.contains_key(post) && data.translations[post].contains_key(language) {
        Some(data.translations[post][language])
    } else {
        None
    }
}

pub open spec fn with_translation(data: Data, post: u128, language: Seq<char>, row: TranslationRow) -> Data {
    let languages = if data.translations.contains_key(post) {
        data.translations[post]
    } else {
        Map::empty()
    };
    Data { translations: data.translations.insert(post, languages.insert(language, row)), ..data }
}

/// その利用者が依頼した、公開中の投稿にある保留中の翻訳の件数
pub uninterp spec fn member_pending_translations(data: Data, uid: Seq<char>) -> int;

pub open spec fn views(values: Seq<String>) -> Seq<Seq<char>> {
    values.map_values(|value: String| value@)
}

} // verus!
