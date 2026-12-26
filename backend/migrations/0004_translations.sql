ALTER TABLE site_settings
    ADD COLUMN daily_translation_limit integer NOT NULL DEFAULT 20 CHECK (daily_translation_limit > 0),
    ADD COLUMN pending_translation_limit integer NOT NULL DEFAULT 100 CHECK (pending_translation_limit > 0);

CREATE TABLE daily_translations (
    member_uid text NOT NULL REFERENCES profiles(firebase_uid) ON DELETE CASCADE,
    day date NOT NULL,
    count integer NOT NULL CHECK (count > 0),
    PRIMARY KEY (member_uid, day)
);

CREATE TABLE translations (
    post_id uuid NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    language text NOT NULL CHECK (language IN ('ja', 'en')),
    status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'published', 'failed')),
    requested_at timestamptz NOT NULL DEFAULT now(),
    body text CHECK (octet_length(body) BETWEEN 1 AND 16384),
    alts text[] CHECK (cardinality(alts) BETWEEN 1 AND 4),
    machine boolean,
    PRIMARY KEY (post_id, language),
    CHECK (
        (status = 'published' AND body IS NOT NULL AND alts IS NOT NULL AND machine IS NOT NULL)
        OR (status <> 'published' AND body IS NULL AND alts IS NULL AND machine IS NULL)
    )
);
CREATE INDEX pending_translations ON translations (requested_at, post_id, language) WHERE status = 'pending';
