CREATE TABLE reactions (
    post_id uuid NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    member_uid text NOT NULL REFERENCES profiles(firebase_uid) ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('like', 'relate', 'learn')),
    PRIMARY KEY (post_id, member_uid, kind)
);
CREATE INDEX reactions_by_member ON reactions (member_uid);

ALTER TABLE tags ADD COLUMN category text NOT NULL DEFAULT 'issue'
    CHECK (category IN ('issue', 'medium', 'context', 'region', 'language'));
UPDATE tags SET category = 'context' WHERE name_en = 'Forms';
CREATE INDEX post_tags_by_tag ON post_tags (tag_id, post_id);

CREATE TABLE tag_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    member_uid text REFERENCES profiles(firebase_uid) ON DELETE SET NULL,
    name text NOT NULL CHECK (octet_length(name) BETWEEN 1 AND 256),
    category text NOT NULL CHECK (category IN ('issue', 'medium', 'context', 'region', 'language')),
    reason text NOT NULL CHECK (octet_length(reason) BETWEEN 1 AND 4096),
    created_at timestamptz NOT NULL DEFAULT now(),
    resolved_at timestamptz,
    resolution text CHECK (resolution IN ('approved', 'merged', 'rejected')),
    tag_id uuid REFERENCES tags(id)
);
CREATE INDEX open_tag_requests ON tag_requests (created_at, id) WHERE resolved_at IS NULL;
CREATE INDEX tag_requests_by_member ON tag_requests (member_uid);
