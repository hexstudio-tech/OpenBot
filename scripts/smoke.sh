#!/usr/bin/env bash
# Only for CI: opens the finished program like a person would, then checks what depends on the system.
# Usage: smoke.sh <data folder> <command that opens RustDot...>
set -euo pipefail
data=$1; shift
url=http://127.0.0.1:7777; jar=$(mktemp)
own="$data/bin/rustdot"; [ "${OS:-}" = Windows_NT ] && own="$own.exe"
# the reason is in this file when there is no terminal
trap 'code=$?; [ $code = 0 ] || { echo "FALLITO (riga $LINENO)"; cat "$data/errore.txt" 2>/dev/null || true; }' EXIT
up() { for _ in $(seq 60); do curl -fsI "$url/api/state" 2>/dev/null | grep -qi x-rustdot && return; sleep 1; done; return 1; }
down() { for _ in $(seq 30); do curl -fs "$url/api/state" >/dev/null 2>&1 || return 0; sleep 1; done; return 1; }
send() { curl -fsS -b "$jar" -c "$jar" -X "$1" "$url$2" -H 'content-type: application/json' -d "$3"; }

"$@"
up; echo "si apre"
test -f "$own"; echo "copia accanto ai dati"
case "$(uname)" in
  Linux) menu=~/.local/share/applications/rustdot.desktop; grep -qF "Exec=\"$own\"" "$menu"; echo "voce nel menù" ;;
  Darwin) ;;
  *) test -f "$(cygpath -u "$APPDATA")/Microsoft/Windows/Start Menu/Programs/RustDot.lnk"; echo "voce nel menù Start" ;;
esac
curl -fs "$url/" | grep -q '<div id="root">'; echo "interfaccia inclusa"

code=$("$own" reset-password | sed -n '1s/.*code=//p' | tr -d '\r')
send POST /api/setup "{\"code\":\"$code\",\"password\":\"solo-per-la-prova\",\"public_url\":\"$url\"}" >/dev/null; echo "password scelta"

# on the Linux runners there is no systemd session to start it
if [ "$(uname)" != Linux ]; then
  send PUT /api/system '{"autostart":true}' >/dev/null
  send GET /api/system '{}' | grep -q '"autostart":true'
  if [ "$(uname)" = Darwin ]; then plutil -lint ~/Library/LaunchAgents/io.github.hexstudio-tech.rustdot.plist; fi
  send PUT /api/system '{"autostart":false}' >/dev/null
  send GET /api/system '{}' | grep -q '"autostart":false'; echo "avvio con il computer"
fi

"$@"; sleep 3; curl -fs http://127.0.0.1:7778/api/state >/dev/null && exit 1
echo "aperto due volte resta uno solo"

# downloads the real cloudflared
send PUT /api/tunnel '{"mode":"quick"}' >/dev/null
for _ in $(seq 60); do state=$(send GET /api/tunnel '{}'); grep -q '"online":true' <<<"$state" && break; sleep 1; done
echo "tunnel: $(grep -o '"online":[a-z]*\|"error":"[^"]*"' <<<"$state" | tr '\n' ' ')"
# GitHub allows 60 anonymous requests an hour per address, and CI machines share theirs
if grep -q '403.*api\.github\.com' <<<"$state"; then echo "ATTENZIONE: cloudflared non provato, limite di GitHub"
else test -f "$data/bin/cloudflared" -o -f "$data/bin/cloudflared.exe" || command -v cloudflared >/dev/null; fi
send PUT /api/tunnel '{"mode":"off"}' >/dev/null

send POST /api/system/quit '{}' >/dev/null || true
down; echo "si spegne"
"$own" --background & up; echo "riparte con i suoi dati"
send GET /api/system '{}' >/dev/null; send POST /api/system/quit '{}' >/dev/null || true
down
