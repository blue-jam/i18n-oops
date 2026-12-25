//! APIの業務ルールと、Verusの契約で共有する補助仕様。
//! 仕様関数は検証時に使用する。
use ::vstd::prelude::*;

use crate::api_policy::{
    AccountStatus, PostContentCheck, RestrictedOperation, TagSaveDecision, TextMetrics,
    UploadField, Withdrawal,
};

verus! {

/// 利用者専用操作
///
/// 投稿の公開・削除・タグ変更、プロフィール更新、投稿の通報を利用者の操作として扱う。
pub open spec fn member_operation_spec(operation: RestrictedOperation) -> bool {
    match operation {
        RestrictedOperation::PublishPost
        | RestrictedOperation::DeletePost
        | RestrictedOperation::SetPostTags
        | RestrictedOperation::UpdateProfile
        | RestrictedOperation::ReportPost => true,
        _ => false,
    }
}

/// 管理者専用操作
///
/// 通報・問い合わせの一覧と対応、投稿の非表示、基本タグの保存を管理者の操作として扱う。
pub open spec fn admin_operation_spec(operation: RestrictedOperation) -> bool {
    match operation {
        RestrictedOperation::ListReports
        | RestrictedOperation::ListInquiries
        | RestrictedOperation::HidePost
        | RestrictedOperation::DismissReport
        | RestrictedOperation::SaveTag
        | RestrictedOperation::CloseInquiry => true,
        _ => false,
    }
}

/// アカウント状態の判定
///
/// 有効な利用者と管理者はそれぞれの役割を持つ。登録行があれば残りは制限中、なければ退会記録に応じて退会済みか未登録になる。
pub open spec fn account_status_spec(kind: Option<&str>, enabled: bool, withdrawn: bool) -> AccountStatus {
    match kind {
        Some(role) if enabled && role@ == "member"@ => AccountStatus::Member,
        Some(role) if enabled && role@ == "admin"@ => AccountStatus::Admin,
        Some(_) => AccountStatus::Restricted,
        None if withdrawn => AccountStatus::Withdrawn,
        None => AccountStatus::Unregistered,
    }
}

/// 退会処理の判定
///
/// 利用者の登録行があればアプリ側のデータを削除する。登録行がなければ退会記録に従ってFirebase側の削除を再試行するか、完了済みとする。それ以外は拒否する。
pub open spec fn withdrawal_action_spec(kind: Option<&str>, firebase_deleted: Option<bool>) -> Withdrawal {
    match kind {
        Some(role) if role@ == "member"@ => Withdrawal::DeleteLocalData,
        Some(_) => Withdrawal::Reject,
        None => match firebase_deleted {
            Some(true) => Withdrawal::AlreadyFinished,
            Some(false) => Withdrawal::RetryFirebase,
            None => Withdrawal::Reject,
        },
    }
}

/// 対応する投稿言語
///
/// 日本語（ja）と英語（en）を受け付ける。
pub open spec fn supported_language_spec(language: Seq<char>) -> bool {
    language == "ja"@ || language == "en"@
}

/// ASCII 1バイトの小文字化
///
/// ASCIIの大文字を対応する小文字に変換し、他のバイトはそのまま返す。
pub open spec fn ascii_lower_byte(byte: u8) -> u8 {
    if b'A' <= byte && byte <= b'Z' {
        (byte + 32) as u8
    } else {
        byte
    }
}

/// 利用者IDに使える文字
///
/// ASCII英数字はどの位置でも使える。ハイフンとアンダースコアは先頭と末尾を除いて使える。
pub open spec fn user_id_byte_allowed(byte: u8, at_edge: bool) -> bool {
    (b'0' <= byte && byte <= b'9')
        || (b'A' <= byte && byte <= b'Z')
        || (b'a' <= byte && byte <= b'z')
        || (!at_edge && (byte == b'-' || byte == b'_'))
}

/// 利用者IDの形式
///
/// 3〜20バイトで、すべてのバイトがその位置で許可された文字であることを求める。
pub open spec fn valid_user_id_spec(bytes: Seq<u8>) -> bool {
    3 <= bytes.len()
        && bytes.len() <= 20
        && forall|i: int|
            0 <= i < bytes.len() ==> user_id_byte_allowed(
                #[trigger] bytes[i],
                i == 0 || i == bytes.len() - 1,
            )
}

/// 利用者IDの小文字化
///
/// 入力と同じ長さで、各バイトにASCIIの小文字化を適用した列を返す。
pub open spec fn lowercase_bytes_spec(input: Seq<u8>) -> Seq<u8> {
    Seq::new(input.len(), |i: int| ascii_lower_byte(input[i]))
}

/// 予約済み利用者ID（文字列）
///
/// 管理・運営用とサービス名の予約IDに、小文字化済みの文字列が一致するかを判定する。
pub open spec fn reserved_user_id_spec(value: Seq<char>) -> bool {
    value == "admin"@
        || value == "administrator"@
        || value == "support"@
        || value == "operator"@
        || value == "system"@
        || value == "i18n-oops"@
        || value == "i18n_oops"@
}

/// 予約済み利用者ID（バイト列）
///
/// 小文字化済みのバイト列を予約IDのASCII表現と照合する。
pub open spec fn reserved_user_id_bytes_spec(bytes: Seq<u8>) -> bool {
    bytes == seq![b'a', b'd', b'm', b'i', b'n']
        || bytes == seq![b'a', b'd', b'm', b'i', b'n', b'i', b's', b't', b'r', b'a', b't', b'o', b'r']
        || bytes == seq![b's', b'u', b'p', b'p', b'o', b'r', b't']
        || bytes == seq![b'o', b'p', b'e', b'r', b'a', b't', b'o', b'r']
        || bytes == seq![b's', b'y', b's', b't', b'e', b'm']
        || bytes == seq![b'i', b'1', b'8', b'n', b'-', b'o', b'o', b'p', b's']
        || bytes == seq![b'i', b'1', b'8', b'n', b'_', b'o', b'o', b'p', b's']
}

/// テキスト入力の制限
///
/// 空欄の可否、バイト数と書記素数の上限、NUL文字の有無を確認する。
pub open spec fn text_within_limits_spec(
    metrics: TextMetrics,
    may_be_empty: bool,
    max_bytes: usize,
    max_graphemes: usize,
) -> bool {
    (may_be_empty || metrics.bytes > 0)
        && metrics.bytes <= max_bytes
        && metrics.graphemes <= max_graphemes
        && !metrics.contains_nul
}

/// 投稿内容の受け付け条件
///
/// 空白を除いた本文が空でなく、本文と全画像の代替テキストがそれぞれの制限を満たし、投稿言語が対応範囲にあることを求める。
pub open spec fn valid_post_content_spec(
    body_trimmed_empty: bool,
    body: TextMetrics,
    language: Seq<char>,
    alts: Seq<TextMetrics>,
) -> bool {
    !body_trimmed_empty
        && text_within_limits_spec(body, false, 16_384, 1_000)
        && supported_language_spec(language)
        && forall|i: int|
            0 <= i < alts.len() ==> text_within_limits_spec(#[trigger] alts[i], true, 4_096, 500)
}

/// 投稿内容のエラー優先順
///
/// 本文の空欄・長さ、投稿言語、本文のNUL文字、画像の代替テキストの順に、最初のエラーを返す。
pub open spec fn post_content_check_spec(
    body_trimmed_empty: bool,
    body: TextMetrics,
    language: Seq<char>,
    alts: Seq<TextMetrics>,
) -> PostContentCheck {
    if body_trimmed_empty || body.bytes == 0 || body.bytes > 16_384 || body.graphemes > 1_000 {
        PostContentCheck::InvalidBody
    } else if !supported_language_spec(language) {
        PostContentCheck::InvalidLanguage
    } else if body.contains_nul {
        PostContentCheck::InvalidBody
    } else if exists|i: int|
        0 <= i < alts.len() && !text_within_limits_spec(#[trigger] alts[i], true, 4_096, 500)
    {
        PostContentCheck::InvalidAlt
    } else {
        PostContentCheck::Valid
    }
}

/// ASCIIの空白・制御バイト
///
/// ASCIIの空白（0x20）以下とDEL（0x7F）を検出する。
pub open spec fn ascii_space_or_control(byte: u8) -> bool {
    byte <= b' ' || byte == 0x7f
}

/// 範囲内のバイト検索
///
/// 開始位置を含み終了位置を含まない範囲に、指定したバイトがあるかを判定する。
pub open spec fn has_byte_in_range(bytes: Seq<u8>, start: int, end: int, target: u8) -> bool {
    exists|i: int| start <= i && i < end && #[trigger] bytes[i] == target
}

/// ASCIIの空白・制御バイトの検査
///
/// 入力の全バイトがASCIIの空白・制御バイトに該当しないことを求める。
pub open spec fn no_ascii_space_or_control(bytes: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < bytes.len() ==> !ascii_space_or_control(#[trigger] bytes[i])
}

/// 問い合わせ先の区切りとドメイン
///
/// 先頭以外に単一の @ があり、その後にピリオドがあることを求める。
pub open spec fn unique_at_with_dotted_domain(bytes: Seq<u8>, at: int) -> bool {
    1 <= at
        && at < bytes.len()
        && bytes[at] == b'@'
        && !has_byte_in_range(bytes, 0, at, b'@')
        && !has_byte_in_range(bytes, at + 1, bytes.len() as int, b'@')
        && has_byte_in_range(bytes, at + 1, bytes.len() as int, b'.')
}

/// 問い合わせの返信先アドレス
///
/// 254バイト以内で、空白や制御文字を含まず、@ の前に文字があり、後ろにピリオドがあることを求める。
pub open spec fn valid_inquiry_address_spec(
    bytes: Seq<u8>,
    has_unicode_space_or_control: bool,
) -> bool {
    bytes.len() <= 254
        && !has_unicode_space_or_control
        && no_ascii_space_or_control(bytes)
        && exists|at: int| #[trigger] unique_at_with_dotted_domain(bytes, at)
}

/// タグIDの昇順
///
/// 後ろにあるIDは手前にあるすべてのIDより大きく、重複がないことを求める。
pub open spec fn strictly_sorted_u128(values: Seq<u128>) -> bool {
    forall|i: int, j: int| #![trigger values[i], values[j]] 0 <= i < j < values.len() ==> values[i] < values[j]
}

/// タグIDの出現済み判定
///
/// 指定した終了位置より手前に、対象のIDが出現するかを判定する。
pub open spec fn in_prefix_u128(values: Seq<u128>, end: int, item: u128) -> bool {
    exists|m: int| 0 <= m < end && #[trigger] values[m] == item
}

/// タグIDの集合の一致
///
/// 入力と正規化結果に同じIDが含まれることを、順序と重複回数を問わず確認する。
pub open spec fn same_tag_set_u128(requested: Seq<u128>, normalized: Seq<u128>) -> bool {
    (forall|i: int| 0 <= i < requested.len() ==> normalized.contains(#[trigger] requested[i]))
        && (forall|i: int| 0 <= i < normalized.len() ==> requested.contains(#[trigger] normalized[i]))
}

/// ページ送りカーソルの区切り
///
/// 最初の縦棒を区切りとし、その前後に少なくとも1バイトずつあることを求める。
pub open spec fn valid_cursor_split_spec(bytes: Seq<u8>, split: usize) -> bool {
    1 <= split
        && (split as int) + 1 < bytes.len()
        && bytes[split as int] == b'|'
        && !has_byte_in_range(bytes, 0, split as int, b'|')
}

/// 投稿アップロードの項目と上限
///
/// 項目名と受け取り済みの個数から、受け付ける項目の種類と1件あたりの最大バイト数を決める。
pub open spec fn next_upload_field_spec(
    name: Seq<char>,
    has_body: bool,
    has_language: bool,
    images: usize,
    alts: usize,
    tags: usize,
) -> Option<(UploadField, usize)> {
    if name == "body"@ && !has_body {
        Some((UploadField::Body, 16_384usize))
    } else if name == "language"@ && !has_language {
        Some((UploadField::Language, 16_384usize))
    } else if name == "alt"@ && alts < 4 {
        Some((UploadField::Alt, 4_096usize))
    } else if name == "tag"@ && tags < 10 {
        Some((UploadField::Tag, 36usize))
    } else if name == "image"@ && images < 4 {
        Some((UploadField::Image, 10_000_000usize))
    } else {
        None
    }
}

/// 基本タグの保存条件
///
/// 日英のラベルを検査し、既存タグは更新する。新規タグは登録件数が0〜99件のときに追加できる。
pub open spec fn decide_tag_save_spec(
    is_existing_tag: bool,
    catalog_count: Option<i64>,
    ja: TextMetrics,
    en: TextMetrics,
) -> TagSaveDecision {
    if !text_within_limits_spec(ja, false, 256, 50) || !text_within_limits_spec(en, false, 256, 50) {
        TagSaveDecision::InvalidTag
    } else if is_existing_tag {
        TagSaveDecision::Update
    } else {
        match catalog_count {
            Some(count) if 0 <= count && count < 100 => TagSaveDecision::Insert,
            _ => TagSaveDecision::TagLimit,
        }
    }
}

/// Firebase認証情報の受け付け条件
///
/// UIDの長さとNUL文字、認証・発行時刻の順序、Googleプロバイダー、テナント指定の有無を確認する。
pub open spec fn firebase_claims_allowed_spec(
    sub_bytes: usize,
    sub_chars: usize,
    sub_has_nul: bool,
    now: u64,
    iat: u64,
    auth_time: u64,
    provider: Seq<char>,
    has_tenant: bool,
) -> bool {
    sub_bytes > 0
        && sub_chars <= 128
        && !sub_has_nul
        && auth_time <= iat
        && iat <= now
        && provider == "google.com"@
        && !has_tenant
}

/// Firebase証明書の残りキャッシュ時間
///
/// 有効期間から経過秒数を引き、残りを0〜86,400秒に収める。
pub open spec fn certificate_cache_ttl_spec(max_age: u64, age: u64) -> int {
    if age >= max_age {
        0
    } else if max_age - age > 86_400 {
        86_400
    } else {
        max_age - age
    }
}

/// 画像の白背景合成
///
/// 1色分の値を不透明度で白と混ぜ、最も近い整数に丸める。
pub open spec fn composite_on_white_spec(channel: u8, alpha: u8) -> int {
    (channel as int * alpha as int + 255 * (255 - alpha as int) + 127) / 255
}

} // verus!
