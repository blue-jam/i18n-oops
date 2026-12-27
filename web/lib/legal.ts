// The terms and the privacy policy describe what the code does. Change them together with the data
// the service stores, the retention in backend/src/store/moderation.rs, and the services it calls.
// docs/operations/retention.md lists the same periods for the operator.
import type { Locale } from "./messages";

export type LegalDocumentName = "terms" | "privacy";

type Section = {
  heading: string;
  body?: string[];
  items?: string[];
  links?: { label: string; href: string }[];
};

type LegalDocument = { title: string; intro: string[]; sections: Section[]; contact: string };

const googlePrivacy = "https://policies.google.com/privacy";
const firebasePrivacy = "https://firebase.google.com/support/privacy";
const ppcForeign = "https://www.ppc.go.jp/personalinfo/legal/kaiseihogohou/#gaikoku";

export const legalDocuments: Record<Locale, Record<LegalDocumentName, LegalDocument>> = {
  ja: {
    terms: {
      title: "利用規約",
      intro: [
        "この規約は、Junpei Nakashima（以下「運営者」）が提供する i18n Oops（以下「本サービス」）の利用条件です。本サービスを利用する方は、この規約に従ってください。",
      ],
      sections: [
        {
          heading: "1. 本サービス",
          body: ["本サービスは、日常で見つけた国際化のつまずきを、画像と本文で共有するサービスです。閲覧にログインは必要ありません。投稿、リアクション、タグの申請、翻訳の依頼、通報には、Googleでログインして利用者登録する必要があります。"],
        },
        {
          heading: "2. アカウント",
          body: [
            "未成年の方は、保護者などの法定代理人の同意を得て利用してください。",
            "アカウントは登録した本人が管理してください。他人になりすまして登録することはできません。ユーザーIDは登録後に変更できません。",
          ],
        },
        {
          heading: "3. 禁止すること",
          body: ["次の投稿や行為はしないでください。"],
          items: [
            "著作権、商標権、肖像権などの権利を侵害すること",
            "個人情報や機密情報を、権限や同意なく投稿すること",
            "個人や企業への誹謗中傷、嫌がらせ、晒し",
            "文化、言語、国、地域、民族など、そのものを攻撃または差別すること（本サービスで扱うのは配慮が足りない設計です）",
            "法令や公序良俗に反すること",
            "宣伝を目的とした投稿や、同じ内容を繰り返す投稿",
            "不正アクセス、利用制限の回避、自動化された大量の送信など、本サービスの運営を妨げること",
          ],
        },
        {
          heading: "4. 投稿の権利",
          body: [
            "投稿する本文、画像、代替テキストの著作権は、投稿者または元の権利者に残ります。投稿者は、自分が投稿してよいものだけを投稿してください。",
            "投稿者は運営者に対し、本サービスの提供と紹介に必要な範囲で、投稿を無償で掲載、複製、送信、縮小・変換、翻訳する非独占的な権利を許諾します。この範囲には、SNSで共有したときに表示される画像と説明文の提供が含まれます。投稿者は、この範囲の利用について著作者人格権を行使しません。",
            "この許諾は、投稿を削除するか退会すると終了します。ただし、バックアップに残る期間と、共有先などの第三者がすでに取得した複製には及びません。",
          ],
        },
        {
          heading: "5. 翻訳",
          body: ["利用者は投稿の翻訳を依頼できます。翻訳は手動で行うため、時間がかかる場合や、行われない場合があります。翻訳の正確さは保証しません。機械翻訳を使った訳文には、その旨を表示します。"],
        },
        {
          heading: "6. 投稿の非表示と利用の停止",
          body: [
            "運営者は、投稿がこの規約に反する、または反するおそれがあると判断した場合、その投稿を非表示にできます。利用者がこの規約に反した場合は、その利用者による投稿などの操作を停止できます。",
            "判断についての問い合わせや、権利侵害の連絡は、問い合わせフォームから送ってください。非表示になった投稿は、投稿者が削除できます。",
          ],
        },
        {
          heading: "7. 削除と退会",
          body: ["利用者は自分の投稿をいつでも削除できます。退会すると、プロフィール、投稿、画像、翻訳、リアクションが削除されます。残る情報と期間は、プライバシーポリシーに記載します。"],
        },
        {
          heading: "8. 利用の上限と変更・終了",
          body: ["1日の投稿数などには上限があります。運営者は、本サービスの内容を変更し、提供を中断または終了することがあります。終了する場合は、緊急のときを除き、事前に本サービス上でお知らせします。"],
        },
        {
          heading: "9. 責任の範囲",
          body: [
            "本サービスは個人が無償で提供するものです。運営者は、投稿の内容の正確さや、本サービスが中断せず不具合がないことを保証しません。投稿の控えは利用者自身で保管してください。",
            "運営者は、故意または重大な過失がある場合を除き、本サービスの利用によって利用者に生じた損害について、直接かつ通常の範囲を超える損害を賠償する責任を負いません。法令により免責や責任の制限が認められない場合は、この定めを適用しません。",
          ],
        },
        {
          heading: "10. 規約の変更",
          body: ["運営者は、利用者の一般の利益に適合する場合や、本サービスの目的に反せず変更に合理的な理由がある場合に、この規約を変更できます。変更するときは、効力が生じる日と内容を、本サービス上で事前にお知らせします。"],
        },
        {
          heading: "11. 準拠法と裁判所",
          body: [
            "この規約には日本法を適用します。本サービスに関する訴訟は、運営者の住所地を管轄する地方裁判所または簡易裁判所を第一審の専属的合意管轄裁判所とします。ただし、利用者が住む国の法令で認められる権利は妨げません。",
            "この規約の日本語版と英語版に違いがある場合は、日本語版を優先します。",
          ],
        },
        { heading: "施行日", body: ["この規約は、本サービスの公開日から適用します。"] },
      ],
      contact: "問い合わせフォーム",
    },
    privacy: {
      title: "プライバシーポリシー",
      intro: ["Junpei Nakashima（以下「運営者」）は、i18n Oops（以下「本サービス」）で扱う利用者の情報を、次のとおり取り扱います。"],
      sections: [
        {
          heading: "1. 運営者",
          body: ["個人情報取扱事業者は Junpei Nakashima です。住所は、問い合わせフォームからご請求があれば、遅滞なくお答えします。"],
        },
        {
          heading: "2. 取得する情報",
          items: [
            "認証の情報：Googleでログインすると、Googleアカウントのメールアドレス、名前、プロフィール画像、ログインの記録を、認証サービスのFirebase Authentication（Google）が保持します。本サービスのデータベースには、利用者を区別するための識別子（Firebase UID）だけを保存し、メールアドレス、名前、画像は保存しません。",
            "利用者が登録する情報：表示名、ユーザーID、既定の投稿言語、登録日時。表示名とユーザーIDは公開されます。",
            "投稿などの情報：本文、画像、代替テキスト、タグ、投稿日時（公開されます）。画像は保存の前に変換し、撮影場所などのメタデータを取り除きます。リアクション、翻訳の依頼、タグの申請、通報の内容と、1日の利用回数も保存します。",
            "問い合わせ：返信先のメールアドレスと本文。利用者のアカウントとは分けて保存します。",
            "アクセスの記録：IPアドレス、日時、アクセス先、ブラウザーの種類など。問い合わせの連続送信を防ぐため、IPアドレスを最長1時間メモリー上で数えます（データベースには保存しません）。",
          ],
        },
        {
          heading: "3. 利用目的",
          items: [
            "ログインと利用者の確認",
            "投稿の公開、共有、翻訳など、本サービスの提供",
            "利用上限の適用、不正利用の防止、障害の調査",
            "通報への対応、権利侵害や規約違反への対応",
            "問い合わせへの回答。返信先のメールアドレスは、ほかの目的に使いません。",
          ],
        },
        {
          heading: "4. 保存期間",
          body: ["期限を過ぎた情報は、自動処理で削除します（実行の間隔は約1時間です）。法令で保存が義務づけられる場合や、紛争への対応に必要な場合は、その範囲で長く保存することがあります。"],
          items: [
            "プロフィール、投稿、画像、翻訳、リアクション：削除または退会まで（非表示になった投稿も同じです）",
            "通報：受け付けから1年。通報者が退会すると、通報者との結び付きを消して内容を残します。対象の投稿が削除されると、通報も削除します。",
            "管理者の対応記録：1年",
            "タグの申請：対応の完了から1年。申請者が退会すると、申請者との結び付きを消します。",
            "問い合わせと返信先：受け付けから1年",
            "1日の利用回数：約30日（退会した場合は、そのときに削除します）",
            "退会の記録（識別子から作ったハッシュ値）：認証アカウントの削除が完了してから30日。完了していない場合は、完了まで保存します。古いログイン情報で再登録されるのを防ぐためです。",
            "アクセスの記録：30日",
            "バックアップ：最大4週間。削除した情報もこの期間は残ります。バックアップから復元した場合は、削除した情報を公開しないようにします。",
          ],
        },
        {
          heading: "5. 外部への提供と委託",
          body: [
            "法令に基づく場合などを除き、本人の同意なく個人情報を第三者に提供しません。情報を販売することはありません。",
            "認証のためにGoogle LLCのFirebase Authenticationを利用しています。Firebase Authenticationは米国のデータセンターで情報を処理します。サーバーとバックアップの保管には、外部の事業者を利用します。",
            "米国の個人情報保護の制度は、個人情報保護委員会の公表する情報を参照してください。Googleは、国際的な基準に基づく安全管理を行うことを公表しています。",
          ],
          links: [
            { label: "Firebaseのプライバシーとセキュリティ", href: firebasePrivacy },
            { label: "個人情報保護委員会：外国の制度の情報", href: ppcForeign },
          ],
        },
        {
          heading: "6. 利用者の端末からの外部送信",
          body: [
            "ログインの機能を提供するため、本サービスのページは、利用者の端末から次の情報をGoogle LLCに送信することがあります。ログインしていないページの表示でも送信する場合があります。",
            "送信する情報：IPアドレス、ブラウザーや端末の情報、参照元のURL、GoogleのCookieなどの識別子。ログインするときは、Googleアカウントの認証情報。",
            "利用目的：運営者はログインと本人確認、不正利用の防止のために使います。Googleでの利用目的は、Googleのプライバシーポリシーを参照してください。",
            "広告やアクセス解析のための送信は行いません。「Xで共有」を押すとXのページに移動し、移動先ではXのポリシーが適用されます。",
          ],
          links: [{ label: "Googleプライバシーポリシー", href: googlePrivacy }],
        },
        {
          heading: "7. ブラウザーに保存する情報",
          body: ["本サービスは、広告や追跡のためのCookieを使いません。ログインの状態はブラウザーに保存し、タブを閉じると消えます。Googleのログイン画面では、GoogleがCookieなどを使います。"],
        },
        {
          heading: "8. 安全管理",
          body: ["通信の暗号化、管理画面へのアクセスを管理専用アカウントに限ること、取得する情報を必要な範囲にとどめることなどにより、情報を安全に管理します。米国で情報を処理することを踏まえ、同国の制度を把握したうえで取り扱います。"],
        },
        {
          heading: "9. 開示・訂正・削除などの請求",
          body: [
            "表示名と既定の投稿言語は設定画面で変更できます。投稿の削除と退会も画面から行えます。",
            "保有する個人情報の利用目的の通知、開示（第三者提供の記録を含みます）、訂正、追加、削除、利用停止、第三者提供の停止の請求や、苦情は、問い合わせフォームで受け付けます。手数料はかかりません。本人であることを確認するため、追加の手続きをお願いする場合があります。",
          ],
        },
        {
          heading: "10. 変更",
          body: ["このポリシーを変更する場合は、本サービス上でお知らせします。利用目的の追加など、法令で同意が必要な変更は、同意を得て行います。"],
        },
        { heading: "施行日", body: ["このポリシーは、本サービスの公開日から適用します。"] },
      ],
      contact: "問い合わせフォーム",
    },
  },
  en: {
    terms: {
      title: "Terms of use",
      intro: ["These terms apply to i18n Oops (the service), provided by Junpei Nakashima (the operator). Please follow them when you use the service."],
      sections: [
        {
          heading: "1. The service",
          body: ["The service is for sharing internationalization mishaps from everyday life, with images and text. You can read without signing in. To post, react, suggest a tag, request a translation or report a post, sign in with Google and create a profile."],
        },
        {
          heading: "2. Accounts",
          body: [
            "If you are a minor, use the service only with the consent of a parent or legal guardian.",
            "You are responsible for your account. Don’t register as someone else. You can’t change your user ID after signup.",
          ],
        },
        {
          heading: "3. What isn’t allowed",
          body: ["Don’t post or do any of the following."],
          items: [
            "Infringe copyrights, trademarks, portrait rights or other rights",
            "Post personal or confidential information without authority or consent",
            "Defame, harass or publicly shame a person or company",
            "Attack or discriminate against a culture, language, country, region or ethnic group. The subject here is design that falls short.",
            "Break the law or offend public order and morals",
            "Advertise, or post the same content repeatedly",
            "Disrupt the service, for example by unauthorized access, evading limits or automated bulk requests",
          ],
        },
        {
          heading: "4. Rights in your posts",
          body: [
            "The copyright in the text, images and alt text stays with you or the original owner. Post only what you are allowed to post.",
            "You grant the operator a non-exclusive, royalty-free permission to display, copy, transmit, resize, convert and translate your posts as far as needed to provide and introduce the service, including the image and description shown when a post is shared on social media. You won’t assert moral rights against these uses.",
            "This permission ends when you delete the post or your account. It doesn’t cover the time the post remains in backups, or copies that third parties already made.",
          ],
        },
        {
          heading: "5. Translations",
          body: ["You can request a translation of a post. Translation is done by hand, so it may take time or not happen. Accuracy isn’t guaranteed. Machine translations are labelled."],
        },
        {
          heading: "6. Hidden posts and suspension",
          body: [
            "The operator may hide a post that breaks, or is likely to break, these terms, and may stop a user who breaks them from posting and other actions.",
            "Use the contact form to ask about a decision or to report a rights violation. You can delete your own hidden posts.",
          ],
        },
        {
          heading: "7. Deleting posts and accounts",
          body: ["You can delete your posts at any time. Deleting your account removes your profile, posts, images, translations and reactions. The privacy policy says what remains and for how long."],
        },
        {
          heading: "8. Limits, changes and closure",
          body: ["There are limits such as the number of posts per day. The operator may change, suspend or close the service. Except in an emergency, closure is announced on the service in advance."],
        },
        {
          heading: "9. Liability",
          body: [
            "An individual provides this service free of charge. The operator doesn’t guarantee that posts are accurate or that the service is uninterrupted or free of faults. Keep your own copies of what you post.",
            "Except in cases of intent or gross negligence, the operator is not liable for damages beyond those that are direct and ordinary. Where the law doesn’t allow this exclusion or limitation, it doesn’t apply.",
          ],
        },
        {
          heading: "10. Changes to these terms",
          body: ["The operator may change these terms when the change benefits users generally, or is reasonable and consistent with the purpose of the service. The change and its effective date are announced on the service in advance."],
        },
        {
          heading: "11. Governing law and courts",
          body: [
            "Japanese law applies. The district or summary court with jurisdiction over the operator’s address has exclusive jurisdiction in the first instance. This doesn’t remove rights you have under the law of the country where you live.",
            "If the Japanese and English versions differ, the Japanese version prevails.",
          ],
        },
        { heading: "Effective date", body: ["These terms apply from the day the service opens to the public."] },
      ],
      contact: "Contact form",
    },
    privacy: {
      title: "Privacy policy",
      intro: ["This is how Junpei Nakashima (the operator) handles information about users of i18n Oops (the service)."],
      sections: [
        {
          heading: "1. Operator",
          body: ["The business handling your personal information is Junpei Nakashima. Ask through the contact form and the operator’s address is provided without delay."],
        },
        {
          heading: "2. Information we collect",
          items: [
            "Authentication: when you sign in with Google, Firebase Authentication (Google) holds your Google account’s email address, name, profile picture and sign-in records. The service’s database stores only an identifier (the Firebase UID), not your email address, name or picture.",
            "Profile: display name, user ID, default post language and registration time. Your display name and user ID are public.",
            "Activity: post text, images, alt text, tags and posting time, which are public. Images are converted before storage and metadata such as location is removed. Reactions, translation requests, tag suggestions, reports and daily usage counts are also stored.",
            "Inquiries: your reply email address and message, kept apart from accounts.",
            "Access records: IP address, time, requested page, browser type and similar. To limit repeated inquiries, IP addresses are counted in memory for up to one hour and aren’t stored in the database.",
          ],
        },
        {
          heading: "3. Purposes",
          items: [
            "Signing you in and identifying you",
            "Providing the service, such as publishing, sharing and translating posts",
            "Applying usage limits, preventing abuse and investigating faults",
            "Handling reports, rights violations and breaches of the terms",
            "Answering inquiries. Your reply address isn’t used for anything else.",
          ],
        },
        {
          heading: "4. Retention",
          body: ["Expired information is deleted automatically, about every hour. It may be kept longer where the law requires it or a dispute makes it necessary."],
          items: [
            "Profile, posts, images, translations and reactions: until deleted or your account is deleted. Hidden posts are the same.",
            "Reports: one year from receipt. If the reporter deletes their account, the report stays without the link to them. Deleting the reported post deletes its reports.",
            "Moderation records: one year",
            "Tag suggestions: one year after they are resolved. Deleting your account removes your link to them.",
            "Inquiries and reply addresses: one year from receipt",
            "Daily usage counts: about 30 days, or until you delete your account",
            "Account deletion record (a hash of the identifier): 30 days after the sign-in account is deleted, or until that deletion succeeds. It stops old sign-in data from registering again.",
            "Access records: 30 days",
            "Backups: up to four weeks, including information you have deleted. After restoring a backup, deleted information is not published again.",
          ],
        },
        {
          heading: "5. Sharing and service providers",
          body: [
            "We don’t give personal information to third parties without your consent, except as required by law. We don’t sell it.",
            "Google LLC’s Firebase Authentication handles sign-in and processes data in data centers in the United States. External providers host the server and backups.",
            "For the United States’ privacy system, see the information published by Japan’s Personal Information Protection Commission. Google states that it applies security measures based on international standards.",
          ],
          links: [
            { label: "Privacy and security in Firebase", href: firebasePrivacy },
            { label: "Personal Information Protection Commission: foreign systems (Japanese)", href: ppcForeign },
          ],
        },
        {
          heading: "6. Data sent from your device to others",
          body: [
            "To provide sign-in, pages may send the following from your device to Google LLC, including when you view a page without signing in.",
            "What is sent: IP address, browser and device information, referring URL, and identifiers such as Google cookies. When you sign in, your Google account credentials.",
            "Purpose: the operator uses it for sign-in, identification and abuse prevention. For Google’s own purposes, see Google’s privacy policy.",
            "Nothing is sent for advertising or analytics. “Share on X” takes you to X, where X’s policies apply.",
          ],
          links: [{ label: "Google Privacy Policy", href: googlePrivacy }],
        },
        {
          heading: "7. Storage in your browser",
          body: ["The service uses no advertising or tracking cookies. Your sign-in state is stored in the browser and cleared when you close the tab. Google uses cookies and similar technology on its sign-in screen."],
        },
        {
          heading: "8. Security",
          body: ["We protect information by encrypting connections, limiting the administration screens to a dedicated account and collecting only what is needed. Because data is processed in the United States, we take that country’s system into account."],
        },
        {
          heading: "9. Your requests",
          body: [
            "You can change your display name and default post language in settings, delete posts and delete your account.",
            "Use the contact form to ask for the purposes of use, disclosure (including records of third-party provision), correction, addition, deletion, suspension of use or of third-party provision, or to complain. There is no fee. We may ask for more steps to confirm your identity.",
          ],
        },
        {
          heading: "10. Changes",
          body: ["Changes to this policy are announced on the service. Changes that legally require consent, such as new purposes, are made with your consent."],
        },
        { heading: "Effective date", body: ["This policy applies from the day the service opens to the public."] },
      ],
      contact: "Contact form",
    },
  },
};
