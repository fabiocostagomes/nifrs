#!/usr/bin/env bash
# Executar antes de publicar uma tag. Os dados e os relatórios ficam nesta máquina.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
previous="${PREVIOUS_NIFRS:-$(command -v nifrs || true)}"
db="${BENCH_DB:-data/nifrs.sqlite}"
next=target/release/nifrs
if [[ ! -x "$previous" || "$previous" -ef "$next" || ! -s "$db" ]]; then
    echo "Indica PREVIOUS_NIFRS com o binário anterior separado e BENCH_DB com a base de referência." >&2
    exit 1
fi
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
python3 -B scripts/contract.py
PYTHONPATH=scripts python3 -B -m unittest discover -s scripts/tests
cargo build --locked --release --bin nifrs
"$next" --db "$db" doctor --deep
python3 -B scripts/check_update.py "$next" "$previous" "$@"
web_args=()
if [[ "${NIFRS_CHECK_WEB:-}" == 1 ]]; then
    web_args+=(--web)
fi
python3 -B scripts/check_watch.py "$next" "${web_args[@]}"
python3 -B scripts/check_interfaces.py "$next" "$db" "$previous" "${web_args[@]}"
reports=$(mktemp -d target/benchmark-XXXXXXXX)
echo "Relatórios em $reports"
args=(--db "$db" --runs "${BENCH_RUNS:-7}")
python3 -B scripts/benchmark.py "${args[@]}" --binary "$previous" --output "$reports/previous.json"
python3 -B scripts/benchmark.py "${args[@]}" --binary "$next" --baseline "$reports/previous.json" --output "$reports/candidate.json"
