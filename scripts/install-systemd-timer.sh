#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
WITH_FULL="false"

if [ "${1:-}" = "--with-full" ]; then
  WITH_FULL="true"
fi

mkdir -p "$UNIT_DIR"

sed "s|%h/Projects/nifrs|$ROOT_DIR|g" "$ROOT_DIR/contrib/systemd/nifrs-sync.service" > "$UNIT_DIR/nifrs-sync.service"
cp "$ROOT_DIR/contrib/systemd/nifrs-sync.timer" "$UNIT_DIR/nifrs-sync.timer"

if [ "$WITH_FULL" = "true" ]; then
  sed "s|%h/Projects/nifrs|$ROOT_DIR|g" "$ROOT_DIR/contrib/systemd/nifrs-sync-full.service" > "$UNIT_DIR/nifrs-sync-full.service"
  cp "$ROOT_DIR/contrib/systemd/nifrs-sync-full.timer" "$UNIT_DIR/nifrs-sync-full.timer"
fi

systemctl --user daemon-reload
systemctl --user enable --now nifrs-sync.timer
if [ "$WITH_FULL" = "true" ]; then
  systemctl --user enable --now nifrs-sync-full.timer
  systemctl --user list-timers nifrs-sync.timer nifrs-sync-full.timer --no-pager
else
  systemctl --user list-timers nifrs-sync.timer --no-pager
fi
echo ""
echo "Timer instalado! Para testar manualmente: systemctl --user start nifrs-sync.service"
echo "Para ver logs: journalctl --user -u nifrs-sync.service -f"
if [ "$WITH_FULL" != "true" ]; then
  echo "Dica: usa '$0 --with-full' para ativar também o timer mensal de data-full."
fi
