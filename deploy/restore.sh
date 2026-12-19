#!/bin/sh
# Restore a backup into a NEW database for a restore drill or recovery:
#   restore.sh <backup.dump.age> <age-identity-file> <target-db>
# Never restores over the live database.
set -eu
backup=$1; identity=$2; target=$3
if [ "$target" = "retailos" ]; then
    echo "refusing to restore over the live database 'retailos'" >&2
    exit 1
fi
createdb "$target"
age -d -i "$identity" "$backup" | pg_restore --no-owner --dbname "$target"
echo "restored into $target; verify with: psql -d $target -c 'select count(*) from journal_entries'"
