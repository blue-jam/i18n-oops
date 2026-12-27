#!/usr/bin/env bash
# Restores a dump into an empty database, then applies the deletions, hidings, withdrawals
# and admin revocations made after it, taken from a newer manifest. Keep the API stopped
# until this succeeds.
set -euo pipefail

: "${DATABASE_URL:?Set DATABASE_URL to an empty database}"
dump=${1:?Usage: restore.sh DUMP MANIFEST}
manifest=${2:?Usage: restore.sh DUMP MANIFEST}

# Check everything before writing: applying a truncated or stale manifest would delete posts.
dumped=$(basename "$dump" | sed -n 's/^db-\([0-9][0-9]*\)\.dump$/\1/p')
generated=$(awk -F'\t' 'NR == 1 && $1 == "generated" { print $3 }' "$manifest")
if ! awk -F'\t' '{ kind = $1; count = $3 } END { exit !(kind == "end" && count == NR - 2) }' "$manifest" ||
   [[ -z $dumped || -z $generated ]]; then
  echo "The manifest is incomplete, or the dump was not named by backup.sh." >&2
  exit 1
fi
if ((generated < dumped)); then
  echo "The manifest is older than the dump." >&2
  exit 1
fi
tables=$(psql -X -A -t -v ON_ERROR_STOP=1 --dbname "$DATABASE_URL" \
  -c "SELECT count(*) FROM pg_tables WHERE schemaname = 'public'")
if [[ $tables != 0 ]]; then
  echo "The database is not empty." >&2
  exit 1
fi

pg_restore --exit-on-error --single-transaction --no-owner --dbname "$DATABASE_URL" "$dump"

{
  cat <<'SQL'
BEGIN;
CREATE TEMP TABLE manifest (kind text, key text, at bigint) ON COMMIT DROP;
COPY manifest FROM STDIN;
SQL
  cat "$manifest"
  cat <<'SQL'
\.

CREATE TEMP TABLE gone ON COMMIT DROP AS
    SELECT firebase_uid AS uid, sha256(convert_to(firebase_uid, 'UTF8')) AS digest
      FROM identities
     WHERE kind = 'member' AND encode(sha256(convert_to(firebase_uid, 'UTF8')), 'hex')
           NOT IN (SELECT key FROM manifest WHERE kind = 'member');

\echo Removing deleted posts
DELETE FROM posts WHERE id::text NOT IN (SELECT key FROM manifest WHERE kind = 'post');
\echo Hiding hidden posts
UPDATE posts p SET hidden_at = to_timestamp(m.at) FROM manifest m
 WHERE m.kind = 'post' AND m.key = p.id::text AND m.at IS NOT NULL AND p.hidden_at IS NULL;
UPDATE reports r SET reviewed_at = now() FROM posts p
 WHERE r.post_id = p.id AND p.hidden_at IS NOT NULL AND r.reviewed_at IS NULL;

\echo Removing withdrawn members
DELETE FROM daily_posts WHERE owner_uid IN (SELECT uid FROM gone);
DELETE FROM identities WHERE firebase_uid IN (SELECT uid FROM gone);
INSERT INTO account_withdrawals (uid_digest) SELECT digest FROM gone ON CONFLICT DO NOTHING;
INSERT INTO account_withdrawals (uid_digest, firebase_deleted_at)
    SELECT decode(key, 'hex'), to_timestamp(at) FROM manifest WHERE kind = 'withdrawal'
    ON CONFLICT (uid_digest) DO UPDATE SET firebase_deleted_at = EXCLUDED.firebase_deleted_at;

\echo Disabling revoked admins
UPDATE identities SET enabled = false
 WHERE kind = 'admin' AND enabled AND encode(sha256(convert_to(firebase_uid, 'UTF8')), 'hex')
       NOT IN (SELECT key FROM manifest WHERE kind = 'admin');
COMMIT;
SQL
} | psql -X -v ON_ERROR_STOP=1 --dbname "$DATABASE_URL"
echo "Committed the restore"
