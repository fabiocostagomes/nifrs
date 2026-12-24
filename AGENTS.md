# Instruções para agentes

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
