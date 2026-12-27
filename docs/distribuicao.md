# Distribuição

As [versões no GitHub](https://github.com/fabiocostagomes/nifrs/releases) incluem cinco binários e `SHA256SUMS.txt`. A versão no Cargo, a tag e o resultado de `nifrs --version` devem coincidir. Antes de criar uma tag, executa a [validação da versão](automacao.md) e confirma o resultado do CI.

## Validação dos pacotes Rust

`cargo package --locked --workspace` empacota e recompila as duas crates, incluindo a interface Web, os tipos de letra e os ficheiros SQL. A publicação no crates.io exige uma conta autorizada. Publica primeiro `nifrs-core` e só depois `nifrs-cli`, quando a versão da dependência já estiver disponível no registo.

## Atualização após a publicação dos binários

`./scripts/update-packaging-sums.sh v0.12.0` obtém os hashes da versão indicada e gera a fórmula Homebrew, o PKGBUILD e os dois manifestos de Windows. Com `makepkg` disponível, atualiza também `.SRCINFO`. Confirma a correspondência dos ficheiros com o arquivo de cada plataforma. A opção `--push-tap` envia a fórmula para o repositório Homebrew.

A partir de `contrib/aur`, usa `makepkg` numa pasta de trabalho limpa para obter o pacote local. A publicação no AUR é uma operação separada com a conta SSH do mantenedor.

## Windows x64

Os manifestos locais apontam para o ZIP da versão correspondente. Confirma o hash, a presença de `nifrs.exe` na pasta indicada e o resultado de `nifrs --version` em cada instalação. Evita instalar os dois em simultâneo no mesmo ambiente.

- [Scoop](https://github.com/ScoopInstaller/Scoop/wiki/App-Manifests) usa o [manifesto JSON](../contrib/windows/nifrs.json). Na raiz do projeto, executa `scoop install .\contrib\windows\nifrs.json`.
- [WinGet](https://learn.microsoft.com/en-us/windows/package-manager/package/manifest) usa o [manifesto YAML](../contrib/windows/FabioCostaGomes.nifrs.yaml). Executa `winget validate --manifest .\contrib\windows\FabioCostaGomes.nifrs.yaml` antes de uma instalação local. Segue as políticas de instalação de manifestos locais do computador.

A geração destes ficheiros não submete pacotes aos catálogos públicos.
