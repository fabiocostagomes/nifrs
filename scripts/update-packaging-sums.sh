#!/usr/bin/env bash
set -euo pipefail

# Atualiza versão e hashes SHA-256 em `contrib/aur/PKGBUILD` e `contrib/homebrew/nifrs.rb`
# a partir do `SHA256SUMS.txt` publicado numa GitHub Release (ex.: `./scripts/update-packaging-sums.sh v0.4.0`).

TAG="${1:-}"
if [ -z "$TAG" ]; then
  echo "Uso: $0 <tag>  (ex.: $0 v0.4.0)" >&2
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

for v in "$SHA_LINUX_X64" "$SHA_LINUX_ARM" "$SHA_MAC_ARM" "$SHA_MAC_X64"; do
  if [ "${#v}" -ne 64 ]; then
    echo "Erro: SHA-256 em falta ou inválido em SHA256SUMS.txt da release $TAG" >&2
    exit 1
  fi
done

cat > "$ROOT_DIR/contrib/aur/PKGBUILD" <<EOF
# Maintainer: Fábio Gomes <fabiogomes127@gmail.com>
pkgname=nifrs-bin
pkgver=${VER}
pkgrel=1
pkgdesc="Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF (CLI, TUI, MCP, HTTP)"
arch=('x86_64' 'aarch64')
url="https://github.com/fabiocostagomes/nifrs"
license=('MIT' 'Apache-2.0')
provides=('nifrs')
conflicts=('nifrs')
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
    doc.install "README.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
EOF

echo "Atualizados contrib/aur/PKGBUILD e contrib/homebrew/nifrs.rb para ${TAG} com SHA-256 verificados."
