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

BUILT_AT="$(jq -r '.built_at' "$MANIFEST")"
ENTITIES="$(jq -r '.total_entities' "$MANIFEST")"
ZST_MB="$(awk -v b="$(jq -r '.zst_size_bytes' "$MANIFEST")" 'BEGIN { printf "%.1f MB", b / 1048576 }')"
SQLITE_MB="$(awk -v b="$(jq -r '.sqlite_size_bytes' "$MANIFEST")" 'BEGIN { printf "%.1f MB", b / 1048576 }')"
INGESTED_BF_YEARS="$(jq -r '[.sources[].fonte | select(startswith("at_beneficios_fiscais_")) | sub("^at_beneficios_fiscais_"; "")] | sort | join(",")' "$MANIFEST")"
INGESTED_BF_YEARS="${INGESTED_BF_YEARS:-nenhum}"
INGESTED_EU_FTS_YEARS="$(jq -r '[.sources[].fonte | select(startswith("eu_fts_")) | sub("^eu_fts_"; "")] | sort | join(",")' "$MANIFEST")"
INGESTED_EU_FTS_YEARS="${INGESTED_EU_FTS_YEARS:-nenhum}"
INGESTED_CONSIG_YEARS="$(jq -r '[.sources[].fonte | select(startswith("at_consignacao_")) | sub("^at_consignacao_"; "")] | sort | join(",")' "$MANIFEST")"
INGESTED_CONSIG_YEARS="${INGESTED_CONSIG_YEARS:-nenhum}"

NOTES="Snapshot gerado a partir de dados abertos oficiais do [dados.gov.pt](https://dados.gov.pt), Portal das Finanças (AT), Comissão Europeia (EU FTS), GLEIF, Banco de Portugal (BPstat) e INE.

- **Gerado em:** \`$BUILT_AT\`
- **Entidades coletivas e públicas:** \`$ENTITIES\`
- **Tamanho SQLite:** \`$SQLITE_MB\` → **Comprimido (\`nifrs.sqlite.zst\`):** \`$ZST_MB\`
- **Portal BASE (detalhe):** \`$BASE_YEARS\` (+ totais históricos acumulados de sempre via \`entidades.json\`)
- **Subvenções & Doações (IGF):** \`$IGF_YEARS\`
- **Benefícios Fiscais (AT — Art.º 15.º-A EBF):** \`$INGESTED_BF_YEARS\`
- **Fundos UE diretos (EU FTS):** \`$INGESTED_EU_FTS_YEARS\`
- **Consignação IRS/IVA (AT):** \`$INGESTED_CONSIG_YEARS\`
- **Fontes oficiais:** AD&C (PT2030, PT2020/MAR2020), Recuperar Portugal (PRR), Comissão Europeia (EU FTS), IMPIC (Portal BASE), IGF (Subvenções & Doações), Autoridade Tributária (Benefícios Fiscais e Consignação IRS/IVA), GLEIF (LEI Level 1 & Level 2), Banco de Portugal (BPstat Central de Balanços), INE (Finanças Municipais) e Startup Portugal.
- **Privacidade / RGPD:** NIFs de pessoas singulares excluídos automaticamente.

Para descarregar localmente:
\`\`\`bash
nifrs update
\`\`\`"

if gh release view "$RELEASE_TAG" >/dev/null 2>&1; then
  echo "==> A atualizar Release $RELEASE_TAG..."
  gh release upload "$RELEASE_TAG" "$BUNDLE" "$MANIFEST" --clobber
  gh release edit "$RELEASE_TAG" --notes "$NOTES"
else
  echo "==> A criar Release $RELEASE_TAG..."
  gh release create "$RELEASE_TAG" "$BUNDLE" "$MANIFEST" \
    --title "Dados Abertos Portugal ($RELEASE_TAG)" \
    --notes "$NOTES"
fi

echo "==> Release $RELEASE_TAG publicada com sucesso!"
