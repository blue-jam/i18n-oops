#!/usr/bin/env bash
# Dumps the database, which also holds the images, into the given directory and removes
# dumps older than the retention period. The file name carries the database's time at the
# end of the dump, which restore.sh compares with the time of the deletion manifest.
set -euo pipefail
umask 077

: "${DATABASE_URL:?Set DATABASE_URL}"
directory=${1:?Usage: backup.sh DIRECTORY}
mkdir -p "$directory"
partial=$(mktemp "$directory/.partial.XXXXXX")
trap 'rm -f "$partial"' EXIT

pg_dump --format=custom --no-owner --dbname "$DATABASE_URL" --file "$partial"
finished=$(psql -X -A -t -v ON_ERROR_STOP=1 --dbname "$DATABASE_URL" \
  -c "SELECT floor(extract(epoch FROM clock_timestamp()))::bigint + 1")
mv "$partial" "$directory/db-$finished.dump"

# 27 days plus the current one stays within the four weeks in the privacy policy.
removed=$(find "$directory" -name 'db-*.dump' -mtime +26 -print -delete | wc -l | tr -d ' ')
echo "Wrote $directory/db-$finished.dump and removed $removed expired dumps"
