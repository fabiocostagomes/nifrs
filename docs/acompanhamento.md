# Acompanhar entidades no nifrs

Para saber o que mudou desde a última edição da base, adiciona um NIF coletivo que exista na edição instalada. A primeira leitura guarda uma referência local. Os registos que já estavam presentes ficam fora dos avisos.

```bash
nifrs watch add 508085888
nifrs watch list
nifrs update
nifrs watch summary
nifrs changes --nif 508085888 --days 30 --limit 50
```

O comando `watch summary` agrupa todas as novidades dos últimos sete dias por entidade, fonte e tipo. Aceita `--days`, `--nif` e `--json`. Para ver os valores anteriores e atuais, usa `changes`. Por omissão, mostra até 100 alterações nos últimos 30 dias. Os dois comandos contam a partir da **data de deteção**.

## O que pode mudar

- No Portal BASE, uma adjudicação significa que a entidade apareceu como fornecedora. Uma compra indica que apareceu como adjudicante. O histórico distingue alterações ao contrato, como um novo preço, das modificações contratuais publicadas em separado.
- Nos [indicadores públicos](indicadores.md), o nifrs compara os atos e requisições da ACSS por ano e área, os papéis no CORDIS por projeto e a data e país do comprador no TED por anúncio e contrato. A primeira edição com estes indicadores estabelece a referência, mesmo para quem já acompanhava a entidade na v0.13.1. As importações locais em `*.indicators.sqlite` ficam de fora.
- Também são acompanhados os dados de identificação, PRR, PT2020, PT2030, fundos europeus diretos, IGF, benefícios fiscais e GLEIF. O nifrs agrupa linhas com a mesma chave e ignora mudanças na ordem de apresentação.

Uma primeira observação pode resultar de mais anos de cobertura, por exemplo após `update --full`. Uma linha ausente pode refletir a cobertura da edição. O nifrs mantém a última observação e não infere cancelamentos. Uma edição anterior à última já observada não faz o histórico recuar. Consulta as [fontes, créditos e limitações](reutilizacao.md) antes de reutilizar valores.

## Notificações opcionais

```bash
nifrs watch notify status
nifrs watch notify weekly
```

As notificações começam desligadas. Escolhe um dos modos por base.

| Comando | Quando recebes o aviso |
|---|---|
| `nifrs watch notify on` | Após cada sincronização com novidades pendentes |
| `nifrs watch notify weekly` | Na primeira entrega ou sincronização após o fim da semana UTC, se houver novidades de semanas concluídas |
| `nifrs watch notify off` | Desliga os avisos e descarta os envios pendentes |

A semana começa à segunda-feira às 00h UTC. Se passarem várias semanas sem entregar avisos, o próximo aviso junta os períodos completos. O resumo da CLI usa uma janela móvel de sete dias, pelo que pode abranger datas diferentes. Mudar de modo limpa os avisos pendentes e preserva o histórico.

O aviso mostra apenas as contagens de novidades e entidades. Usa `notify-send` em Linux, `osascript` em macOS e PowerShell em Windows. Se o comando falhar, o nifrs conserva o aviso para nova tentativa. A apresentação depende da sessão gráfica e das permissões do sistema.

### Entregar avisos sem atualizar a base

Usa `nifrs watch notify test` para enviar um aviso de teste ao sistema, mesmo com as notificações desligadas. O teste não altera as preferências, a lista ou a fila. A aceitação do pedido pelo sistema não garante que o aviso seja visível, por exemplo em modo de concentração.

`nifrs watch notify deliver` verifica apenas o histórico local e entrega o que estiver pendente. Funciona mesmo se a base principal estiver temporariamente indisponível. Não descarrega dados, não subscreve entidades nem muda o modo de notificação. Se usares `--db`, indica o mesmo caminho que usaste para acompanhar as entidades.

Ao executar `watch sync`, `watch summary`, `changes`, `update` ou ao construir uma nova edição com `build`, a sincronização continua a verificar os avisos. Se só atualizas a base ao domingo, a semana ainda está em curso nessa altura. Para receber o resumo na segunda-feira, agenda a entrega na tua sessão de utilizador.

#### Linux com systemd

O temporizador opcional tenta a entrega todos os dias às 09h UTC e recupera uma execução perdida quando volta a estar ativo. Na pasta do projeto, com o comando `nifrs` acessível no PATH do gestor systemd do utilizador, executa os comandos seguintes.

```bash
units="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
install -d "$units"
install -m 644 contrib/systemd/nifrs-watch.service contrib/systemd/nifrs-watch.timer "$units/"
systemctl --user daemon-reload
systemctl --user enable --now nifrs-watch.timer
systemctl --user list-timers nifrs-watch.timer
```

Para parar as tentativas diárias, usa `systemctl --user disable --now nifrs-watch.timer`. Os temporizadores de publicação das bases são independentes. Em macOS ou Windows podes agendar o mesmo comando `nifrs watch notify deliver` na sessão do utilizador.

#### Recuperar após uma interrupção

Repete `nifrs watch sync` para voltar a comparar a edição instalada. A lista, as observações, as alterações e a fila são atualizadas na mesma transação. Conserva os ficheiros auxiliares SQLite junto do histórico para permitir a recuperação. Se o processo terminar depois de o sistema aceitar o aviso e antes de o nifrs confirmar a entrega no disco, o aviso pode repetir-se. A mudança continua a aparecer uma só vez no histórico.

## Histórico privado na Web

1. Corre `nifrs serve --watch` e abre a ligação privada apresentada no terminal.
2. Escolhe a entidade e o período. Abre uma alteração para comparar os valores. Os totais incluem todo o período e a lista apresenta as 200 alterações mais recentes.
3. Depois de uma sincronização, usa **Atualizar lista** para reler o histórico. Para voltar a abrir a vista após recarregar a página, usa novamente a ligação do terminal.

Guarda a ligação como um segredo. Quem tiver acesso à máquina e à ligação poderá consultar a lista e o histórico enquanto o servidor estiver ativo. A chave sai da barra de endereço ao abrir a página. O nifrs não a grava no armazenamento do navegador. Fecha o separador e termina o servidor com Ctrl+C para invalidar a chave.

Esta vista funciona apenas num endereço de loopback, como `127.0.0.1`, e abre o histórico só para leitura. O servidor normal, a demonstração pública, a API `/api/v1` e o MCP não disponibilizam esta consulta.

## Onde ficam os dados

O histórico fica num ficheiro SQLite local ao lado da base, por exemplo `nifrs.sqlite.watch.sqlite`. Cada caminho indicado em `--db` tem uma lista independente. Protege o ficheiro e as cópias de segurança. Os pacotes públicos não o incluem. A base principal mantém o esquema v11.

Usa `nifrs watch remove 508085888` para apagar a subscrição, as observações, o histórico e os avisos pendentes dessa entidade. Se voltares a adicioná-la, a edição instalada passa a ser a nova referência.
