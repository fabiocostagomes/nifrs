#!/usr/bin/env bash
set -euo pipefail

# Constrói o snapshot completo do nifrs a partir do dados.gov.pt (com cache incremental)
# e publica/atualiza a GitHub Release `data-latest` apenas se o SHA-256 mudar.
#
# Variáveis opcionais:
#   BASE_YEARS="2024,2025,2026"
#   IGF_YEARS="2020,2021,2022,2023,2024,2025"
#   BF_YEARS="2019,2020,2021,2022,2023,2024,2025"
#   EU_FTS_YEARS="2019,2020,2021,2022,2023,2024,2025"
#   CONSIGNACAO_YEARS="2015,2016,2017,2018,2019,2020,2021,2022,2023,2024,2025"
#   CACHE_DIR="./cache/release"
#   OUT_DB="./data/nifrs.sqlite"
#   BUNDLE_DIR="./data/bundle"
#   ONLY_EXPLICIT="false"
#   FORCE_UPLOAD="false"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

RELEASE_TAG="${RELEASE_TAG:-data-latest}"
BASE_YEARS="${BASE_YEARS:-2024,2025,2026}"
IGF_YEARS="${IGF_YEARS:-2020,2021,2022,2023,2024,2025}"
BF_YEARS="${BF_YEARS:-2019,2020,2021,2022,2023,2024,2025}"
EU_FTS_YEARS="${EU_FTS_YEARS:-2019,2020,2021,2022,2023,2024,2025}"
CONSIGNACAO_YEARS="${CONSIGNACAO_YEARS:-2015,2016,2017,2018,2019,2020,2021,2022,2023,2024,2025}"
CACHE_DIR="${CACHE_DIR:-./cache/release}"
OUT_DB="${OUT_DB:-./data/nifrs.sqlite}"
BUNDLE_DIR="${BUNDLE_DIR:-./data/bundle}"
ONLY_EXPLICIT="${ONLY_EXPLICIT:-false}"
FORCE_UPLOAD="${FORCE_UPLOAD:-false}"
SYNC_LOCAL_DB="${SYNC_LOCAL_DB:-false}"

echo "==> A compilar nifrs (--release)..."
cargo build --release --bin nifrs

EXTRA_ARGS=()
if [ "$ONLY_EXPLICIT" = "true" ]; then
  EXTRA_ARGS+=(--only-explicit-licenses)
fi

echo "==> A construir base de dados SQLite e bundle zstd..."
mkdir -p "$(dirname "$OUT_DB")"
export SQLITE_TMPDIR="${SQLITE_TMPDIR:-$(cd "$(dirname "$OUT_DB")" && pwd)}"
./target/release/nifrs build \
  --from-source \
  --cache-dir "$CACHE_DIR" \
  --output "$OUT_DB" \
  --bundle-dir "$BUNDLE_DIR" \
  --base-years "$BASE_YEARS" \
  --igf-years "$IGF_YEARS" \
  --bf-years "$BF_YEARS" \
  --eu-fts-years "$EU_FTS_YEARS" \
  --consignacao-years "$CONSIGNACAO_YEARS" \
  "${EXTRA_ARGS[@]}"

MANIFEST="$BUNDLE_DIR/manifest.json"
BUNDLE="$BUNDLE_DIR/nifrs.sqlite.zst"

if [ "$SYNC_LOCAL_DB" = "true" ]; then
  LOCAL_DB="${XDG_DATA_HOME:-$HOME/.local/share}/nifrs/nifrs.sqlite"
  mkdir -p "$(dirname "$LOCAL_DB")"
  cp "$OUT_DB" "$LOCAL_DB.sync.tmp" && mv "$LOCAL_DB.sync.tmp" "$LOCAL_DB"
  echo "==> Base de dados local sincronizada: $LOCAL_DB"
fi

NEW_SHA="$(jq -r '.sqlite_sha256' "$MANIFEST")"
OLD_SHA=""
TMP_OLD="$(mktemp)"
trap 'rm -f "$TMP_OLD"' EXIT

if gh release download "$RELEASE_TAG" -p manifest.json -O "$TMP_OLD" --clobber 2>/dev/null; then
  OLD_SHA="$(jq -r '.sqlite_sha256 // ""' "$TMP_OLD")"
fi

echo "==> Novo SHA-256:     $NEW_SHA"
echo "==> Anterior SHA-256: ${OLD_SHA:-<nenhum>}"

if [ "$FORCE_UPLOAD" != "true" ] && [ "$NEW_SHA" = "$OLD_SHA" ]; then
  echo "==> Sem alterações nos dados — Release $RELEASE_TAG já está atualizada."
  exit 0
fi

NOTES="$(./scripts/snapshot-notes.sh "$MANIFEST" "$RELEASE_TAG")"

if gh release view "$RELEASE_TAG" >/dev/null 2>&1; then
  echo "==> A atualizar Release $RELEASE_TAG..."
  # Só anunciar o novo SHA-256 depois de enviar a base de dados.
  gh release upload "$RELEASE_TAG" "$BUNDLE" --clobber
  gh release upload "$RELEASE_TAG" "$MANIFEST" --clobber
  gh release edit "$RELEASE_TAG" --notes "$NOTES"
else
  echo "==> A criar Release $RELEASE_TAG..."
  gh release create "$RELEASE_TAG" "$BUNDLE" "$MANIFEST" \
    --title "Dados Abertos Portugal ($RELEASE_TAG)" \
    --notes "$NOTES"
fi

echo "==> Release $RELEASE_TAG publicada com sucesso!"
