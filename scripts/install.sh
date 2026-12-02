#!/usr/bin/env bash
# Compila OpenBot e lo avvia come servizio dell'utente. Rieseguilo per aggiornare.
set -euo pipefail
cd "$(dirname "$0")/.."

for tool in cargo npm cc; do
  command -v "$tool" >/dev/null || { echo "Manca $tool: installalo e riprova." >&2; exit 1; }
done

(cd web && npm ci && npm run build)
cargo build --release
install -Dm755 target/release/openbot "$HOME/.local/bin/openbot"

mkdir -p "$HOME/.config/systemd/user"
cat > "$HOME/.config/systemd/user/openbot.service" <<'UNIT'
[Unit]
Description=OpenBot

[Service]
ExecStart=%h/.local/bin/openbot
Restart=on-failure

[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload
systemctl --user enable openbot
systemctl --user restart openbot
sleep 1
journalctl --user -u openbot -n 4 --no-pager -o cat
echo "Per tenerlo acceso anche senza aver fatto l'accesso al computer: loginctl enable-linger"
