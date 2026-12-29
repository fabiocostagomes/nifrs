# Instruções para agentes

## Validação local

- Corre `./scripts/check-fast.sh` para verificar a formatação, o contrato público e os testes Python sem compilar Rust. A comparação do contrato precisa das tags Git e do histórico da última versão.
- Para testar uma área em Rust, mantém o workspace e filtra pelo nome, por exemplo `cargo test --locked --workspace query::tests`. Alternar entre pacotes pode recompilar dependências.
- Antes de abrir um PR, corre também `cargo clippy --locked --workspace --all-targets -- -D warnings` e `cargo test --locked --workspace`.

## Revisão de código com CodeRabbit

O repositório [fabiocostagomes/nifrs](https://github.com/fabiocostagomes/nifrs) usa o CodeRabbit para rever pull requests.

Enquanto o repositório tiver menos de 10 estrelas, o review **não arranca sozinho**. Sempre que abrires ou atualizares um pull request contra `main`:

1. Espera o CI (`fmt`, Clippy e testes) arrancar ou terminar.
2. No próprio pull request, publica um comentário cujo conteúdo seja exatamente:

```
@coderabbitai review
```

3. Se o CodeRabbit ainda não tiver comentado e precisares de uma revisão completa do PR, usa:

```
@coderabbitai full review
```

Regras:

- Um comando por comentário, sozinho na linha, fora de blocos de código.
- Não peças o review em issues; só em pull requests.
- Não cries o comentário se o pull request for draft, salvo pedido explícito.
- Os reviews saem em português de Portugal.
