FROM postgres:17-alpine
RUN apk add --no-cache age rclone
COPY backup.sh restore.sh /usr/local/bin/
CMD ["/bin/sh", "-c", "while true; do /usr/local/bin/backup.sh || echo 'BACKUP FAILED'; sleep 86400; done"]
