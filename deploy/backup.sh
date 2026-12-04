#!/bin/sh
# Backs the database up every PP_OFFICE_BACKUP_EVERY seconds and keeps
# PP_OFFICE_BACKUP_DAYS days of copies. `once` makes one copy and exits.
set -eu
dir=${PP_OFFICE_BACKUP_DIR:-/backups}
every=${PP_OFFICE_BACKUP_EVERY:-86400}
days=${PP_OFFICE_BACKUP_DAYS:-14}

copy() {
  file="$dir/pp-office-$(date -u +%Y%m%dT%H%M%SZ).db"
  pp-office-server backup "$file"
  # Old copies go only after a new one was written.
  find "$dir" -name 'pp-office-*.db' -mtime "+$days" -delete
}

[ "${1:-}" = once ] && { copy; exit; }
while :; do
  copy || echo "backup failed" >&2
  sleep "$every"
done
