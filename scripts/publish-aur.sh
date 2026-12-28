#!/usr/bin/env bash
# Envia contrib/aur/{PKGBUILD,.SRCINFO} para o AUR. Executar depois de update-packaging-sums.sh.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../contrib/aur"
source_dir="$PWD"
remote="${AUR_REMOTE:-ssh://aur@aur.archlinux.org/nifrs-bin.git}"
key="${AUR_KEY:-$HOME/.ssh/nifrs_aur_ed25519}"

makepkg --printsrcinfo | diff -u .SRCINFO - || { echo "Atualiza .SRCINFO antes de publicar." >&2; exit 1; }
version="$(awk '$1 == "pkgver" {v=$3} $1 == "pkgrel" {r=$3} END {print v "-" r}' .SRCINFO)"
author="$(git config user.name)"
email="$(git config user.email)"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
# Chave do servidor com a impressão digital publicada em https://aur.archlinux.org/
echo "aur.archlinux.org aur.archlinux.org:22 SSH-2.0-OpenSSH_10.6
ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEuBKrPzbawxA/k2g6NcyV5jmqwJ2s+zpgZGZ7tpLIcN" > "$tmp/known_hosts"
export GIT_SSH_COMMAND="ssh -i '$key' -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile='$tmp/known_hosts' -o StrictHostKeyChecking=yes"

git -c init.defaultBranch=master clone --quiet "$remote" "$tmp/repo"
cd "$tmp/repo"
cp "$source_dir/PKGBUILD" "$source_dir/.SRCINFO" .
git add PKGBUILD .SRCINFO
if git diff --cached --quiet; then
    echo "O AUR já tem a versão $version."
    exit 0
fi
git -c user.name="$author" -c user.email="$email" commit --quiet -m "nifrs-bin $version"
git push --quiet origin HEAD:master
echo "Publicado no AUR: nifrs-bin $version."
