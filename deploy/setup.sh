#!/usr/bin/env bash
# First-time server setup: writes deploy/prod.env with strong random
# passwords, then starts everything. Run on the server from the repo folder:
#   deploy/setup.sh shop.example.com
# WhatsApp and off-site backup values can be added to deploy/prod.env later.
set -euo pipefail
cd "$(dirname "$0")"

domain="${1:-}"
[ -n "$domain" ] || { echo "usage: deploy/setup.sh <domain pointing at this server>" >&2; exit 1; }
command -v docker >/dev/null || { echo "Install Docker first: https://docs.docker.com/engine/install/ubuntu/" >&2; exit 1; }
rand() { openssl rand -base64 32 | tr -d '/+=' | cut -c1-32; }

if [ -f prod.env ]; then
  echo "deploy/prod.env already exists; keeping it."
else
  sed -e "s|^RETAILOS_DOMAIN=.*|RETAILOS_DOMAIN=$domain|" \
      -e "s|^POSTGRES_SUPERUSER_PASSWORD=.*|POSTGRES_SUPERUSER_PASSWORD=$(rand)|" \
      -e "s|^RETAILOS_OWNER_DB_PASSWORD=.*|RETAILOS_OWNER_DB_PASSWORD=$(rand)|" \
      -e "s|^RETAILOS_WHATSAPP_VERIFY_TOKEN=.*|RETAILOS_WHATSAPP_VERIFY_TOKEN=$(rand)|" \
      prod.env.example > prod.env
  chmod 600 prod.env
  echo "Wrote deploy/prod.env (only root/you can read it). Back it up somewhere safe."
fi
[ -f rclone.conf ] || touch rclone.conf
mkdir -p customer-web

docker compose -f compose.prod.yml --env-file prod.env up -d --build
echo "Waiting for https://$domain/v1/health ..."
for _ in $(seq 1 60); do
  if curl -fsS "https://$domain/v1/health" >/dev/null 2>&1; then
    echo "Server is up: https://$domain"
    echo "Next: create the shop (docs/RUNBOOK.md section 2) and install the apps (docs/DEPLOY.md)."
    exit 0
  fi
  sleep 5
done
echo "Not answering yet. Check: docker compose -f deploy/compose.prod.yml logs --tail 50" >&2
exit 1
