ALTER TABLE operators RENAME TO identities;
ALTER TABLE identities ADD COLUMN kind text NOT NULL DEFAULT 'legacy'
    CHECK (kind IN ('legacy', 'member', 'admin'));
-- Archive the prototype ownership separately from Firebase UIDs. A former
-- tester can register again without inheriting any prototype posts or quota.
CREATE TEMP TABLE prototype_owners ON COMMIT DROP AS
    SELECT firebase_uid AS old_uid, 'legacy:' || gen_random_uuid()::text AS archive_uid
    FROM identities;
INSERT INTO identities (firebase_uid, kind, enabled)
    SELECT archive_uid, 'legacy', false FROM prototype_owners;
UPDATE posts p SET owner_uid = a.archive_uid FROM prototype_owners a WHERE p.owner_uid = a.old_uid;
UPDATE daily_posts d SET owner_uid = a.archive_uid FROM prototype_owners a WHERE d.owner_uid = a.old_uid;
DELETE FROM identities i USING prototype_owners a WHERE i.firebase_uid = a.old_uid;

ALTER TABLE identities ALTER COLUMN enabled DROP DEFAULT;
ALTER TABLE identities ALTER COLUMN kind DROP DEFAULT;
ALTER TABLE identities ADD CONSTRAINT legacy_disabled CHECK (kind <> 'legacy' OR NOT enabled);

CREATE TABLE profiles (
    firebase_uid text PRIMARY KEY REFERENCES identities(firebase_uid) ON DELETE CASCADE,
    user_id text NOT NULL UNIQUE CHECK (user_id ~ '^[a-z0-9][a-z0-9_-]{1,18}[a-z0-9]$'),
    display_name text NOT NULL CHECK (octet_length(display_name) BETWEEN 1 AND 512),
    default_language text CHECK (default_language IN ('ja', 'en')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX posts_by_owner ON posts (owner_uid, created_at DESC, id DESC);

CREATE TABLE account_withdrawals (
    uid_digest bytea PRIMARY KEY,
    withdrawn_at timestamptz NOT NULL DEFAULT now(),
    firebase_deleted_at timestamptz
);

ALTER TABLE posts ADD COLUMN hidden_at timestamptz;

CREATE TABLE reports (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    post_id uuid NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    reporter_uid text NOT NULL REFERENCES profiles(firebase_uid) ON DELETE CASCADE,
    reason text NOT NULL CHECK (octet_length(reason) BETWEEN 1 AND 4096),
    created_at timestamptz NOT NULL DEFAULT now(),
    reviewed_at timestamptz,
    UNIQUE (post_id, reporter_uid)
);
CREATE INDEX reports_by_reporter ON reports (reporter_uid);

CREATE TABLE moderation_actions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_uid text NOT NULL REFERENCES identities(firebase_uid),
    post_id uuid NOT NULL,
    action text NOT NULL CHECK (action IN ('hide', 'dismiss_report')),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE tags (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name_ja text NOT NULL UNIQUE CHECK (octet_length(name_ja) BETWEEN 1 AND 256),
    name_en text NOT NULL UNIQUE CHECK (octet_length(name_en) BETWEEN 1 AND 256)
);
INSERT INTO tags (name_ja, name_en) VALUES
    ('人名', 'Names'), ('日付・時刻', 'Dates and times'), ('翻訳', 'Translation'),
    ('数値・通貨', 'Numbers and currencies'), ('文字表示', 'Text rendering'),
    ('入力フォーム', 'Forms');

CREATE TABLE post_tags (
    post_id uuid NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    tag_id uuid NOT NULL REFERENCES tags(id) ON DELETE RESTRICT,
    PRIMARY KEY (post_id, tag_id)
);

CREATE TABLE inquiries (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    reply_to text NOT NULL CHECK (octet_length(reply_to) BETWEEN 3 AND 254),
    body text NOT NULL CHECK (octet_length(body) BETWEEN 1 AND 8192),
    created_at timestamptz NOT NULL DEFAULT now(),
    reviewed_at timestamptz
);
