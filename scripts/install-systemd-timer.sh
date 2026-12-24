#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"

mkdir -p "$UNIT_DIR"

sed "s|%h/Projects/nifrs|$ROOT_DIR|g" "$ROOT_DIR/contrib/systemd/nifrs-sync.service" > "$UNIT_DIR/nifrs-sync.service"
cp "$ROOT_DIR/contrib/systemd/nifrs-sync.timer" "$UNIT_DIR/nifrs-sync.timer"

systemctl --user daemon-reload
systemctl --user enable --now nifrs-sync.timer
systemctl --user list-timers nifrs-sync.timer --no-pager
echo ""
echo "Timer instalado! Para testar manualmente: systemctl --user start nifrs-sync.service"
echo "Para ver logs: journalctl --user -u nifrs-sync.service -f"
