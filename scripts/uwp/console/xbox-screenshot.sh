#!/usr/bin/env bash
# Saves what is on the screen of the Xbox right now, through Device Portal (docs/porting/uwp-xbox.md,
# section 5). Adapted from the script of the same name of a sister project.
#
#   XBOX_HOST=<console address> scripts/uwp/console/xbox-screenshot.sh [out.png]
#
# Set XBOX_USER and XBOX_PASS too if Device Portal authentication is turned on in Dev Home.
set -euo pipefail
HOST="${XBOX_HOST:?Set XBOX_HOST to the address of the Xbox (shown in Dev Home)}"
OUT="${1:-xbox-$(date +%Y%m%d-%H%M%S).png}"
AUTH=()
[[ -n "${XBOX_USER:-}" ]] && AUTH=(--user "$XBOX_USER:${XBOX_PASS:-}")
curl -fsSk "${AUTH[@]}" -o "$OUT" "https://$HOST:11443/ext/screenshot?download=true"
echo "$OUT"
