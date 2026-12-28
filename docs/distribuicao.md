# Distribuição

As [versões no GitHub](https://github.com/fabiocostagomes/nifrs/releases) incluem cinco binários e `SHA256SUMS.txt`. A versão no Cargo, a tag e o resultado de `nifrs --version` devem coincidir. Antes de criar uma tag, executa a [validação da versão](automacao.md) e confirma o resultado do CI.

## Pacotes Rust

`cargo package --locked --workspace` empacota e recompila as duas crates, incluindo a interface Web, os tipos de letra e os ficheiros SQL. Para ensaiar os passos da publicação sem enviar ficheiros, usa o seguinte comando na raiz do repositório.

```bash
cargo publish --locked --workspace --dry-run
```

A [publicação no crates.io](https://doc.rust-lang.org/cargo/reference/publishing.html) exige conta autorizada e endereço de correio confirmado. Na primeira publicação, o token tem de permitir a criação de novas crates. Publica `nifrs-core` antes de `nifrs-cli`. A CLI depende da versão correspondente do núcleo. Verifica a disponibilidade da versão no registo antes de anunciar a instalação.

## Atualização após a publicação dos binários

`./scripts/update-packaging-sums.sh v0.17.0` obtém os hashes da versão indicada e gera a fórmula Homebrew, o PKGBUILD e os dois manifestos de Windows. Com `makepkg` disponível, atualiza também `.SRCINFO`. Confirma a correspondência dos ficheiros com o arquivo de cada plataforma. A opção `--push-tap` envia a fórmula para o repositório Homebrew.

## Arch Linux

Numa pasta limpa com os dois ficheiros de [contrib/aur](../contrib/aur), verifica os metadados e constrói o pacote local.

```bash
makepkg --printsrcinfo | diff -u .SRCINFO -
makepkg --verifysource
makepkg
pkg/nifrs-bin/usr/bin/nifrs --version
```

Para [publicar no AUR](https://wiki.archlinux.org/title/AUR_submission_guidelines), associa a chave pública SSH ao perfil do mantenedor e confirma a [impressão digital do servidor](https://aur.archlinux.org/). Depois de atualizar os hashes, `./scripts/publish-aur.sh` envia a nova versão com a chave `~/.ssh/nifrs_aur_ed25519`, ou com a indicada em `AUR_KEY`. O repositório `ssh://aur@aur.archlinux.org/nifrs-bin.git` deve receber apenas `PKGBUILD` e `.SRCINFO` na branch `master`. Mantém os binários, os arquivos descarregados e as credenciais fora do Git.

## Windows x64

A [validação da v0.12.0 em Windows Server 2025](https://github.com/fabiocostagomes/nifrs/actions/runs/52103333026) instalou o ZIP oficial com cada gestor numa máquina independente. Em ambos os casos, o comando devolveu `nifrs 0.12.0`, a ajuda de `doctor` abriu e a desinstalação removeu o comando. O [teste de instalação](../.github/workflows/windows-packages.yml) é repetido ao enviar alterações nos manifestos ou nesse workflow.

Os exemplos usam o PowerShell na raiz do repositório, com o gestor escolhido já instalado. Escolhe uma opção. Os ficheiros locais permitem instalar a versão indicada sem depender da inclusão nos catálogos públicos.

### Scoop

O [manifesto do Scoop](../contrib/windows/nifrs.json) identifica a pasta a extrair e verifica o SHA-256 do ZIP. Consulta o [formato dos manifestos](https://github.com/ScoopInstaller/Scoop/wiki/App-Manifests).

```powershell
scoop install (Resolve-Path .\contrib\windows\nifrs.json).Path
nifrs --version
```

Para remover, executa `scoop uninstall nifrs`.

### WinGet

A [instalação por manifesto local](https://learn.microsoft.com/en-us/windows/package-manager/winget/install) exige que a política de Windows permita `LocalManifestFiles`. O teste ativa essa opção apenas no ambiente temporário. Conserva o [manifesto YAML](../contrib/windows/FabioCostaGomes.nifrs.yaml) da versão instalada para a remoção.

```powershell
$manifest = (Resolve-Path .\contrib\windows\FabioCostaGomes.nifrs.yaml).Path
winget validate --manifest $manifest
winget install --manifest $manifest --scope user
```

Abre um novo terminal e confirma a versão com `nifrs --version`. Para [desinstalar](https://learn.microsoft.com/en-us/windows/package-manager/winget/uninstall), usa o mesmo manifesto. A pesquisa por identificador do catálogo pode falhar para um pacote local.

```powershell
winget uninstall --manifest .\contrib\windows\FabioCostaGomes.nifrs.yaml --scope user
```
