# Compatibilidade das integrações

A API de consulta usa o prefixo `/api/v1`. A versão do programa, a versão da API HTTP e a versão do esquema SQLite evoluem separadamente. A [especificação OpenAPI 3.1](../crates/nifrs-cli/src/openapi.json) cobre as rotas JSON e os relatórios. Para a obter diretamente da versão instalada, executa `nifrs serve` e abre [a descrição local](http://127.0.0.1:8080/api/v1/openapi.json).

- Trata o NIF como uma cadeia de nove dígitos. Uma consulta direta de ficha inexistente devolve HTTP 404. Na comparação, verifica `found` antes de usar `summary`.
- Os campos obrigatórios de cada resposta estão em `required`. Aceita campos adicionais. Um campo opcional pode estar ausente. Um valor nulo indica ausência de informação. Os montantes são em euros e os prazos em dias.
- Uma evolução compatível pode acrescentar campos e novas rotas. A remoção de campos obrigatórios e as mudanças de tipo ou significado exigem uma nova versão da API ou um período de migração documentado. Antes da versão 1.0 do programa, este compromisso abrange os campos documentados na especificação. As tabelas SQLite internas podem mudar.
- Usa `--json` na CLI. Os textos, o HTML e a disposição do terminal podem mudar. Os erros de argumentos HTTP podem vir em texto simples e os erros da aplicação incluem `error` em JSON.
- No MCP, lê `result.isError` e o texto de `result.content`. As ferramentas `entity_indicators`, `entity_market`, `data_sources_status` e `database_diagnostics` devolvem JSON no texto. A última executa o diagnóstico rápido. Usa `nifrs doctor --deep` na CLI para verificar todo o SQLite.
- A validação VIES e as duas consultas individuais ao INE contactam serviços externos. As restantes consultas funcionam offline. A lista `watch` e o seu histórico estão disponíveis na CLI e, mediante opção explícita, na [sessão local](acompanhamento.md#histórico-privado-na-web) de `serve --watch` (leitura) ou `serve --watch-edit` (edição). A API pública e o MCP continuam sem acesso. Os dados importados voluntariamente para `*.indicators.sqlite` tornam-se consultáveis pela API e pelo MCP. Mantém o servidor em `127.0.0.1` se só quiseres acesso local. Os dossiês HTML e Markdown incluem apenas dados calculados a partir da base principal.

## Indicadores desde a v0.13.0

`status` pode incluir `indicator_coverage`. Cada elemento indica a fonte, o período, as entidades elegíveis e com correspondência, o número de observações e a percentagem de correspondência. A ausência do campo numa base antiga equivale a uma lista vazia. No resultado de `indicators`, os objetos de `extra` passam a indicar `origin` (`public` ou `local`). Os públicos incluem ainda `attribution` e `license_url`. Lê os [campos e limitações de cada fonte](indicadores.md) antes de combinar edições.

## Verificação

`scripts/check-release.sh` verifica as rotas locais, compara o estado com o binário anterior, confronta os indicadores da CLI, da API e do MCP e compara as 16 consultas de referência. Os testes usam uma base oficial com os dados do município de Ponte de Lima e arrancam o serviço em loopback numa porta temporária. As rotas VIES e INE com acesso à rede ficam de fora. Para repetir apenas a integração, executa o comando seguinte.

```bash
python3 -B scripts/check_interfaces.py target/release/nifrs data/nifrs.sqlite "$(command -v nifrs)"
```

Com Chrome e Playwright, acrescenta `--web` para testar também a rede de relações, a concentração e a comparação na interface.

## Acompanhamento na v0.14.0

O JSON de `changes` conserva os campos anteriores e acrescenta `kind`. Os tipos são `award`, `purchase`, `contract`, `contract_changed`, `amendment`, `indicator_added`, `indicator_changed`, `added` e `changed`. Os registos BASE antigos podem não distinguir o papel da entidade. Os novos incluem `adjudicatario` e `adjudicante` com valores 0 ou 1. Os identificadores de fonte dos indicadores públicos são `acss`, `cordis` e `ted`.

`watch summary --json` devolve `days`, `total` e `groups`. Cada grupo contém `nif`, `name`, `source`, `kind` e `count`. O total independe do limite de `changes`. A consulta privada da Web é interna à aplicação e fica fora da especificação OpenAPI.

## Avisos na v0.14.1

`watch notify test --json` e `watch notify deliver --json` devolvem `sent` com um valor booleano. O primeiro envia um aviso de teste e o segundo só tenta entregar avisos pendentes elegíveis. Um valor falso com código de saída zero indica que nada estava pronto para entrega. Se o comando do sistema falhar, o processo termina com erro e mantém os avisos pendentes para nova tentativa. A sincronização de dados continua a sinalizar falhas de entrega em stderr sem invalidar os dados já registados.

## Painel privado na v0.15.0

A base principal mantém o esquema v11 e o histórico local mantém a versão 1. Ao guardar um mínimo, o nifrs cria no histórico uma tabela opcional e um gatilho SQLite que filtra a entrada de novos avisos na fila. A v0.14.1 pode continuar a usar o histórico. Para voltar a incluir todas as alterações nos avisos, guarda zero antes de recuares de versão.

Os filtros e os resumos CSV e HTML pertencem ao painel local. Mantêm-se os formatos JSON da CLI, da API pública e do MCP. O modo `--watch` continua só de leitura. As operações de escrita exigem `--watch-edit`, a chave da sessão e a origem local respetiva.

## Nomes e CAE na v0.15.1

Os formatos JSON mantêm-se. O valor de `nome_principal` muda nas entidades com nomes mal codificados ou cortados na origem. Usa o NIF como chave e evita comparar nomes entre edições. O CAE vem do PRR e pode diferir da atividade principal registada no INE.

A CLI termina com o código 141 quando o leitor fecha o pipe antes do fim da resposta.

## Mercado na v0.16.0

O esquema SQLite e as respostas anteriores mantêm-se. A rota `/api/v1/entities/{nif}/market`, o comando `market` e a ferramenta MCP `entity_market` devolvem o mesmo objeto. `concentracao` tem um elemento por papel e `comparacao` pode estar vazia se não houver contratos na categoria pedida ou se a base for anterior ao esquema v10. Um código CPV inválido devolve HTTP 400. Lê os [critérios e limitações](mercado.md) antes de interpretar as medianas.

Na v0.16.1, a categoria usada sem `cpv` passa a ser a de maior valor com pelo menos três contratos. Indica `cpv` para obter sempre a mesma categoria. Cada elemento de `categorias` inclui `valor_total` e a lista está ordenada por valor, com as categorias de menos de três contratos no fim.
