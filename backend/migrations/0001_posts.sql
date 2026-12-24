CREATE TABLE operators (
    firebase_uid text PRIMARY KEY CHECK (char_length(firebase_uid) BETWEEN 1 AND 128),
    enabled boolean NOT NULL DEFAULT true
);

CREATE TABLE posts (
    id uuid PRIMARY KEY,
    owner_uid text NOT NULL REFERENCES operators(firebase_uid) ON DELETE RESTRICT,
    body text NOT NULL CHECK (octet_length(body) BETWEEN 1 AND 16384),
    language text NOT NULL CHECK (language IN ('ja', 'en')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX posts_newest ON posts (created_at DESC, id DESC);

CREATE TABLE daily_posts (
    owner_uid text NOT NULL,
    day date NOT NULL,
    count integer NOT NULL CHECK (count > 0),
    PRIMARY KEY (owner_uid, day)
);

CREATE TABLE post_images (
    id uuid PRIMARY KEY,
    post_id uuid NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    position smallint NOT NULL CHECK (position BETWEEN 0 AND 3),
    alt text NOT NULL CHECK (octet_length(alt) <= 4096),
    width integer NOT NULL CHECK (width BETWEEN 1 AND 4096),
    height integer NOT NULL CHECK (height BETWEEN 1 AND 4096),
    jpeg bytea NOT NULL,
    thumbnail bytea NOT NULL,
    UNIQUE (post_id, position)
);

CREATE TABLE site_settings (
    id boolean PRIMARY KEY DEFAULT true CHECK (id),
    daily_post_limit integer NOT NULL DEFAULT 20 CHECK (daily_post_limit > 0)
);
INSERT INTO site_settings DEFAULT VALUES;
