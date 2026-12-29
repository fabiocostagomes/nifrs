# Distribuição

As [versões no GitHub](https://github.com/fabiocostagomes/nifrs/releases) incluem cinco binários e `SHA256SUMS.txt`. A versão no Cargo, a tag e o resultado de `nifrs --version` devem coincidir. Antes de criar uma tag, executa a [validação da versão](automacao.md) e confirma o resultado do CI.

## Pacotes Rust

`cargo package --locked --workspace` empacota e recompila as duas crates, incluindo a interface Web, os tipos de letra e os ficheiros SQL. Para ensaiar os passos da publicação sem enviar ficheiros, usa o seguinte comando na raiz do repositório.

```bash
cargo publish --locked --workspace --dry-run
```

Os pacotes [`nifrs-core`](https://crates.io/crates/nifrs-core) e [`nifrs-cli`](https://crates.io/crates/nifrs-cli) estão no crates.io desde a v0.19.0. Ao enviar uma tag, o [workflow da versão](../.github/workflows/release.yml) compila os binários e verifica os dois pacotes a partir do mesmo commit. Se tudo passar, publica primeiro no GitHub e depois no crates.io. Confirma depois a instalação numa pasta temporária.

```bash
(
  pasta="$(mktemp -d)" || exit 1
  trap 'rm -rf -- "$pasta"' EXIT
  cargo install nifrs-cli --locked --root "$pasta" &&
    "$pasta/bin/nifrs" --version
)
```

A [publicação](https://doc.rust-lang.org/cargo/reference/publishing.html) é definitiva. Uma versão pode ser retirada das novas instalações com `cargo yank`, mas não pode ser apagada nem substituída.

### Autorização

O workflow usa a [publicação de confiança](https://crates.io/docs/trusted-publishing) do crates.io. O GitHub comprova a origem do pedido e recebe um token que dura 30 minutos, por isso não há tokens guardados no repositório. O job que publica não compila nada, para que o código das dependências não possa pedir esse token. Cada pacote tem de autorizar a mesma origem em **Settings → Trusted Publishing**.

| Campo | Valor |
|---|---|
| Repository owner | `fabiocostagomes` |
| Repository name | `nifrs` |
| Workflow filename | `release.yml` |
| Environment name | `crates-io` |

O ambiente `crates-io` do repositório só aceita a branch `main` e as tags começadas por `v`.

### Repetir após uma falha

Se só a publicação no crates.io falhar, repete esse passo na execução original, com **Re-run failed jobs**. Também o podes iniciar à parte. Os pacotes já publicados mantêm-se e os binários não são gerados de novo.

```bash
gh workflow run release.yml -f tag=v0.19.0 -f apenas_crates=true
```

## Atualização após a publicação dos binários

`./scripts/update-packaging-sums.sh v0.19.0` obtém os hashes da versão indicada e gera a fórmula Homebrew, o PKGBUILD e os dois manifestos de Windows. Com `makepkg` disponível, atualiza também `.SRCINFO`. Confirma a correspondência dos ficheiros com o arquivo de cada plataforma. A opção `--push-tap` envia a fórmula para o repositório Homebrew.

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
