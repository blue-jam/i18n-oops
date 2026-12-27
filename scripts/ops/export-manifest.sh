#!/usr/bin/env bash
# Writes the list of what still exists: posts, hidden posts, members, enabled admins and
# withdrawals. restore.sh removes from a restored backup whatever this list no longer has.
# It holds post IDs and hashes of account IDs, and no content.
set -euo pipefail
umask 077

: "${DATABASE_URL:?Set DATABASE_URL}"
output=${1:?Usage: export-manifest.sh FILE}
partial=$(mktemp "$output.XXXXXX")
trap 'rm -f "$partial"' EXIT

psql -X -q -v ON_ERROR_STOP=1 --dbname "$DATABASE_URL" > "$partial" <<'SQL'
CREATE TEMP VIEW manifest AS
    SELECT 'post' AS kind, id::text AS key,
           floor(extract(epoch FROM hidden_at))::bigint AS at
      FROM posts
    UNION ALL
    SELECT i.kind, encode(sha256(convert_to(i.firebase_uid, 'UTF8')), 'hex'), NULL
      FROM identities i WHERE i.kind = 'member' OR (i.kind = 'admin' AND i.enabled)
    UNION ALL
    SELECT 'withdrawal', encode(uid_digest, 'hex'),
           floor(extract(epoch FROM firebase_deleted_at))::bigint
      FROM account_withdrawals;
-- One statement, so every row comes from the same snapshot.
COPY (
    SELECT 'generated', '', floor(extract(epoch FROM statement_timestamp()))::bigint
    UNION ALL SELECT * FROM manifest
    UNION ALL SELECT 'end', '', count(*) FROM manifest
) TO STDOUT;
SQL
mv "$partial" "$output"
echo "Wrote $output with $(($(wc -l < "$output") - 2)) entries"
