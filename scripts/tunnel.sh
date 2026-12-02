#!/usr/bin/env bash
# Rende OpenBot raggiungibile da internet attraverso Cloudflare.
#   scripts/tunnel.sh                    indirizzo temporaneo, per provare
#   scripts/tunnel.sh bot.esempio.it     indirizzo fisso su un dominio gestito da Cloudflare
set -euo pipefail
host=${1:-}
url="http://${OPENBOT_ADDR:-127.0.0.1:7777}"
bin=$(command -v cloudflared) || { echo "Installa prima cloudflared." >&2; exit 1; }

if [ -z "$host" ]; then
  exec "$bin" tunnel --url "$url"
fi

[ -f "$HOME/.cloudflared/cert.pem" ] || "$bin" tunnel login
if [ "$("$bin" tunnel list --name openbot --output json)" = "[]" ]; then
  "$bin" tunnel create openbot
fi
# si ferma se il nome è già usato da altro, senza sovrascriverlo
"$bin" tunnel route dns openbot "$host"

mkdir -p "$HOME/.config/systemd/user"
cat > "$HOME/.config/systemd/user/openbot-tunnel.service" <<UNIT
[Unit]
Description=Tunnel Cloudflare per OpenBot

[Service]
ExecStart=$bin tunnel --no-autoupdate --url $url run openbot
Restart=always
RestartSec=5

[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload
systemctl --user enable openbot-tunnel
systemctl --user restart openbot-tunnel
echo "Fatto: https://$host"
echo "Ora scrivi questo indirizzo in OpenBot: Impostazioni, Indirizzi."
