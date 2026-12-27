export const communityMessages = {
  ja: {
    newest: "新着順", popular: "人気順", order: "並び順", filter: "すべての選択タグを含む投稿", apply: "表示",
    tags: "タグ一覧", requestTag: "タグを申請", tagName: "タグ名", category: "分類", tagRequests: "タグ申請",
    issue: "失敗の種類", medium: "対象の種類", context: "利用場面", region: "国・地域", language: "言語",
    approve: "新規タグとして承認", merge: "既存タグに統合", reject: "却下", empty: "未処理の依頼はありません。",
    reactions: "リアクション", like: "いいね", relate: "自分も経験した", learn: "勉強になった",
    signInToReact: "ログインしてリアクションする",
    translations: "翻訳", original: "原文を表示", translated: "翻訳を表示", machine: "機械翻訳",
    requestTranslation: "翻訳を依頼", requestWithPost: "投稿後に翻訳を依頼する",
    tagRequestLimit: "確認待ちの申請は5件までです。管理者の確認後に申請できます。",
    pending: "翻訳待ち", failed: "翻訳に失敗しました。再依頼できます。",
    dailyLimit: "本日の翻訳依頼の上限に達しました。", queueFull: "翻訳依頼が混み合っています。時間をおいてお試しください。",
    publish: "訳文を公開", markFailed: "失敗として記録", translatedBody: "本文の訳文", translatedAlt: "代替テキストの訳文",
    signInToTranslate: "ログインして翻訳を依頼する", translationRequestFailed: "原文を公開しました。翻訳を依頼できなかったため、投稿詳細から再試行してください。",
  },
  en: {
    newest: "Newest", popular: "Popular", order: "Sort by", filter: "Posts matching every selected tag", apply: "Apply",
    tags: "Browse tags", requestTag: "Suggest a tag", tagName: "Tag name", category: "Category", tagRequests: "Tag requests",
    issue: "Type of issue", medium: "Type of material", context: "Context", region: "Country or region", language: "Language",
    approve: "Approve as a new tag", merge: "Merge with an existing tag", reject: "Reject", empty: "No pending requests.",
    reactions: "Reactions", like: "Like", relate: "Happened to me", learn: "I learned something",
    signInToReact: "Sign in to react",
    translations: "Translations", original: "Show original", translated: "Show translation", machine: "Machine translation",
    requestTranslation: "Request a translation", requestWithPost: "Request a translation after posting",
    tagRequestLimit: "You can have up to five requests awaiting review. Try again after they are reviewed.",
    pending: "Translation pending", failed: "Translation failed. You can request it again.",
    dailyLimit: "You have reached today's translation request limit.", queueFull: "The translation queue is full. Please try again later.",
    publish: "Publish translation", markFailed: "Mark as failed", translatedBody: "Translated post", translatedAlt: "Translated alternative text",
    signInToTranslate: "Sign in to request a translation", translationRequestFailed: "Your original post is live. Request the translation again from this page.",
  },
} as const;

export const tagCategories = ["issue", "medium", "context", "region", "language"] as const;
