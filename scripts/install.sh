#!/usr/bin/env bash
# Per chi compila dal sorgente su Linux: compila RustDot e lo avvia come servizio. Rieseguilo per aggiornare.
set -euo pipefail
cd "$(dirname "$0")/.."

for tool in cargo npm cc; do
  command -v "$tool" >/dev/null || { echo "Manca $tool: installalo e riprova." >&2; exit 1; }
done

(cd web && npm ci && npm run build)
cargo build --release
target/release/rustdot autostart
systemctl --user restart rustdot
sleep 1
journalctl --user -u rustdot -n 4 --no-pager -o cat
