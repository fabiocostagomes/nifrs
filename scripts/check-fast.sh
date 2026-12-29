#!/usr/bin/env bash
# Verificações locais sem compilar o projeto nem carregar uma base de dados.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

cargo fmt --all -- --check
python3 -B scripts/contract.py
PYTHONPATH=scripts python3 -B -m unittest discover -s scripts/tests
