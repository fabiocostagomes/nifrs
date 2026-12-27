#!/usr/bin/env bash
set -euo pipefail

# Interface dos temporizadores e do workflow self-hosted. Ver README para opções.
cd "$(dirname "${BASH_SOURCE[0]}")/.."
cargo build --locked --release --bin nifrs
exec python3 -B scripts/publish_snapshot.py
