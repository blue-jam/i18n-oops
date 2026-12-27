-- A report stays in the review queue after its reporter withdraws, without the link to them.
ALTER TABLE reports ALTER COLUMN reporter_uid DROP NOT NULL;
ALTER TABLE reports DROP CONSTRAINT reports_reporter_uid_fkey;
ALTER TABLE reports ADD CONSTRAINT reports_reporter_uid_fkey
    FOREIGN KEY (reporter_uid) REFERENCES profiles(firebase_uid) ON DELETE SET NULL;
