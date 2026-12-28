#!/usr/bin/env bash
set -euo pipefail

# Atualiza versão e hashes SHA-256 em `contrib/aur/PKGBUILD` (+ `.SRCINFO`) e `contrib/homebrew/nifrs.rb`
# a partir do `SHA256SUMS.txt` publicado numa GitHub Release (ex.: `./scripts/update-packaging-sums.sh v0.7.0 [--push-tap]`).

TAG="${1:-}"
PUSH_TAP="false"
if [ "${2:-}" = "--push-tap" ]; then
  PUSH_TAP="true"
fi
if [ -z "$TAG" ]; then
  echo "Uso: $0 <tag> [--push-tap]  (ex.: $0 v0.7.0 --push-tap)" >&2
  exit 1
fi
VER="${TAG#v}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP_SUMS="$(mktemp)"
trap 'rm -f "$TMP_SUMS"' EXIT

gh release download "$TAG" -p SHA256SUMS.txt -O "$TMP_SUMS" --clobber

get_sum() {
  local target="$1"
  awk -v f="nifrs-${TAG}-${target}.tar.gz" '$2 == f { print $1 }' "$TMP_SUMS"
}

SHA_LINUX_X64="$(get_sum x86_64-unknown-linux-gnu)"
SHA_LINUX_ARM="$(get_sum aarch64-unknown-linux-gnu)"
SHA_MAC_ARM="$(get_sum aarch64-apple-darwin)"
SHA_MAC_X64="$(get_sum x86_64-apple-darwin)"
SHA_WINDOWS="$(awk -v f="nifrs-${TAG}-x86_64-pc-windows-msvc.zip" '$2 == f { print $1 }' "$TMP_SUMS")"

for v in "$SHA_LINUX_X64" "$SHA_LINUX_ARM" "$SHA_MAC_ARM" "$SHA_MAC_X64" "$SHA_WINDOWS"; do
  if [[ ! "$v" =~ ^[0-9a-f]{64}$ ]]; then
    echo "Erro: SHA-256 em falta ou inválido em SHA256SUMS.txt da release $TAG" >&2
    exit 1
  fi
done

python3 -B "$ROOT_DIR/scripts/windows_manifests.py" "$TAG" "$SHA_WINDOWS" "$ROOT_DIR/contrib/windows"

cat > "$ROOT_DIR/contrib/aur/PKGBUILD" <<EOF
# Maintainer: Fábio Gomes <fabiogomes127@gmail.com>
pkgname=nifrs-bin
pkgver=${VER}
pkgrel=1
pkgdesc="Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF (CLI, TUI, MCP, HTTP)"
arch=('x86_64' 'aarch64')
url="https://github.com/fabiocostagomes/nifrs"
license=('MIT OR Apache-2.0' 'OFL-1.1')
depends=('glibc' 'gcc-libs')
provides=('nifrs')
conflicts=('nifrs')
options=('!strip' '!debug')
source_x86_64=("nifrs-v\${pkgver}-x86_64-unknown-linux-gnu.tar.gz::\${url}/releases/download/v\${pkgver}/nifrs-v\${pkgver}-x86_64-unknown-linux-gnu.tar.gz")
source_aarch64=("nifrs-v\${pkgver}-aarch64-unknown-linux-gnu.tar.gz::\${url}/releases/download/v\${pkgver}/nifrs-v\${pkgver}-aarch64-unknown-linux-gnu.tar.gz")
# Atualizado automaticamente a partir de \`SHA256SUMS.txt\` via \`scripts/update-packaging-sums.sh <tag>\`
sha256sums_x86_64=('${SHA_LINUX_X64}')
sha256sums_aarch64=('${SHA_LINUX_ARM}')

package() {
  local target_arch
  if [ "\$CARCH" = "aarch64" ]; then
    target_arch="aarch64-unknown-linux-gnu"
  else
    target_arch="x86_64-unknown-linux-gnu"
  fi
  local dir="\${srcdir}/nifrs-v\${pkgver}-\${target_arch}"
  install -Dm755 "\${dir}/nifrs" "\${pkgdir}/usr/bin/nifrs"
  install -Dm644 "\${dir}/LICENSE-MIT" "\${pkgdir}/usr/share/licenses/\${pkgname}/LICENSE-MIT"
  install -Dm644 "\${dir}/LICENSE-APACHE" "\${pkgdir}/usr/share/licenses/\${pkgname}/LICENSE-APACHE"
  install -Dm644 "\${dir}/DM-SANS-OFL.txt" "\${pkgdir}/usr/share/licenses/\${pkgname}/DM-SANS-OFL.txt"
  install -Dm644 "\${dir}/README.md" "\${pkgdir}/usr/share/doc/\${pkgname}/README.md"
}
EOF

cat > "$ROOT_DIR/contrib/homebrew/nifrs.rb" <<EOF
class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "${VER}"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/${TAG}/nifrs-${TAG}-aarch64-apple-darwin.tar.gz"
      sha256 "${SHA_MAC_ARM}"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/${TAG}/nifrs-${TAG}-x86_64-apple-darwin.tar.gz"
      sha256 "${SHA_MAC_X64}"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/${TAG}/nifrs-${TAG}-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "${SHA_LINUX_ARM}"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/${TAG}/nifrs-${TAG}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "${SHA_LINUX_X64}"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md", "DM-SANS-OFL.txt"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
EOF

echo "Atualizados os pacotes para AUR, Homebrew, WinGet e Scoop para ${TAG} com SHA-256 verificados."

if command -v makepkg >/dev/null 2>&1; then
  (cd "$ROOT_DIR/contrib/aur" && makepkg --printsrcinfo > .SRCINFO)
  echo "Atualizado contrib/aur/.SRCINFO via makepkg."
fi

if [ "$PUSH_TAP" = "true" ]; then
  TAP_REPO="${HOMEBREW_TAP_REPO:-fabiocostagomes/homebrew-tap}"
  TMP_TAP="$(mktemp -d)"
  trap 'rm -f "$TMP_SUMS"; rm -rf "$TMP_TAP"' EXIT
  gh repo clone "$TAP_REPO" "$TMP_TAP" -- --depth 1
  mkdir -p "$TMP_TAP/Formula"
  cp "$ROOT_DIR/contrib/homebrew/nifrs.rb" "$TMP_TAP/Formula/nifrs.rb"
  (
    cd "$TMP_TAP"
    if git diff --quiet Formula/nifrs.rb; then
      echo "Homebrew tap ($TAP_REPO) já está atualizado para ${TAG}."
    else
      git add Formula/nifrs.rb
      git commit -m "chore: atualizar fórmula nifrs para ${TAG}"
      git push origin main
      echo "Homebrew tap ($TAP_REPO) atualizado para ${TAG}."
    fi
  )
fi
