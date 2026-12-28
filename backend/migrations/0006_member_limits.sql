-- One member must not be able to fill the report list or the translation queue.
ALTER TABLE site_settings
    ADD COLUMN daily_report_limit integer NOT NULL DEFAULT 10 CHECK (daily_report_limit > 0),
    ADD COLUMN member_pending_translation_limit integer NOT NULL DEFAULT 5
        CHECK (member_pending_translation_limit > 0);

CREATE TABLE daily_reports (
    member_uid text NOT NULL REFERENCES profiles(firebase_uid) ON DELETE CASCADE,
    day date NOT NULL,
    count integer NOT NULL CHECK (count > 0),
    PRIMARY KEY (member_uid, day)
);

-- Who asked, kept only while the request is pending.
ALTER TABLE translations
    ADD COLUMN requester_uid text REFERENCES profiles(firebase_uid) ON DELETE SET NULL;
CREATE INDEX translations_by_requester ON translations (requester_uid) WHERE requester_uid IS NOT NULL;
