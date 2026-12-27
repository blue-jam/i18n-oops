#!/usr/bin/env bash
# Rehearses a restore in two throwaway databases on the server of DATABASE_URL, which must
# end with the database name and have no query string.
set -euo pipefail

: "${DATABASE_URL:?Set DATABASE_URL}"
cd "$(dirname "$0")/../.."
server=$DATABASE_URL
work=$(mktemp -d)
source_db="restore_source_$$"
target_db="restore_target_$$"
run() { psql -X -q -A -t -v ON_ERROR_STOP=1 --dbname "$1" "${@:2}"; }
cleanup() {
  run "$server" -c "DROP DATABASE IF EXISTS $source_db" -c "DROP DATABASE IF EXISTS $target_db"
  rm -rf "$work"
}
trap cleanup EXIT
run "$server" -c "CREATE DATABASE $source_db" -c "CREATE DATABASE $target_db"
source_url=${server%/*}/$source_db
target_url=${server%/*}/$target_db
for migration in backend/migrations/*.sql; do
  run "$source_url" --single-transaction -f "$migration"
done

post() { echo "00000000-0000-0000-0000-00000000000$1"; }
run "$source_url" <<SQL
INSERT INTO identities (firebase_uid, kind, enabled)
VALUES ('stays', 'member', true), ('leaves', 'member', true), ('revoked', 'admin', true);
INSERT INTO profiles (firebase_uid, user_id, display_name) VALUES ('stays', 'stays', 'S'), ('leaves', 'leaves', 'L');
INSERT INTO posts (id, owner_uid, body, language) VALUES
  ('$(post 1)', 'stays', 'kept', 'en'), ('$(post 2)', 'stays', 'deleted later', 'en'),
  ('$(post 3)', 'stays', 'hidden later', 'en'), ('$(post 4)', 'leaves', 'withdrawn later', 'en');
INSERT INTO daily_posts VALUES ('leaves', current_date, 1);
SQL
DATABASE_URL=$source_url scripts/ops/backup.sh "$work"
dump=("$work"/db-*.dump)
sleep 2

# The same statements as the application: delete, hide, withdraw and revoke.
run "$source_url" <<SQL
DELETE FROM posts WHERE id = '$(post 2)';
UPDATE posts SET hidden_at = now() WHERE id = '$(post 3)';
DELETE FROM posts WHERE owner_uid = 'leaves';
DELETE FROM daily_posts WHERE owner_uid = 'leaves';
DELETE FROM identities WHERE firebase_uid = 'leaves';
INSERT INTO account_withdrawals (uid_digest) VALUES (sha256(convert_to('leaves', 'UTF8')));
UPDATE identities SET enabled = false WHERE firebase_uid = 'revoked';
SQL
DATABASE_URL=$source_url scripts/ops/export-manifest.sh "$work/manifest"

# A truncated or stale manifest must be refused before anything is written.
sed '$d' "$work/manifest" > "$work/truncated"
awk -F'\t' 'BEGIN { OFS = "\t" } NR == 1 { $3 = 1 } { print }' "$work/manifest" > "$work/stale"
for bad in truncated stale; do
  if DATABASE_URL=$target_url scripts/ops/restore.sh "${dump[0]}" "$work/$bad" 2>/dev/null; then
    echo "Accepted the $bad manifest" >&2
    exit 1
  fi
done

DATABASE_URL=$target_url scripts/ops/restore.sh "${dump[0]}" "$work/manifest"

actual=$(run "$target_url" -c "
  SELECT concat_ws('|',
    (SELECT string_agg(body || ':' || (hidden_at IS NOT NULL), ',' ORDER BY body) FROM posts),
    (SELECT string_agg(firebase_uid || ':' || enabled, ',' ORDER BY firebase_uid) FROM identities),
    (SELECT count(*) FROM daily_posts),
    (SELECT count(*) FROM account_withdrawals WHERE uid_digest = sha256(convert_to('leaves', 'UTF8'))))")
expected="hidden later:true,kept:false|revoked:false,stays:true|0|1"
if [[ $actual != "$expected" ]]; then
  echo "Expected $expected but got $actual" >&2
  exit 1
fi
echo "The restore rehearsal passed"
