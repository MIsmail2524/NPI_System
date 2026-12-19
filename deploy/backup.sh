#!/bin/sh
# Encrypted daily database backup. The dump is encrypted with `age` for
# BACKUP_AGE_RECIPIENT (public key); only the holder of the private key,
# kept OFF the server, can restore. Optional off-site copy with rclone.
set -eu
stamp=$(date -u +%Y%m%dT%H%M%SZ)
file="/backups/retailos-${stamp}.dump.age"
pg_dump --format=custom --no-owner | age -r "$BACKUP_AGE_RECIPIENT" > "${file}.tmp"
mv "${file}.tmp" "$file"
echo "backup written: $file ($(du -h "$file" | cut -f1))"
if [ -n "${BACKUP_REMOTE:-}" ]; then
    rclone copy "$file" "$BACKUP_REMOTE"
    echo "copied off-site to $BACKUP_REMOTE"
fi
find /backups -name 'retailos-*.dump.age' -mtime +"${BACKUP_KEEP_DAYS:-30}" -delete
