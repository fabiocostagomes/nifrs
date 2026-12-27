# Estudo de integração do SIOE da DGAEP

A v0.13.0 avalia a ligação de entidades públicas ao Sistema de Informação da Organização do Estado (SIOE). A integração dos dados fica pendente de uma exportação reproduzível e de confirmação das condições de reutilização.

## Informação disponível

O [manual de dados públicos da DGAEP de setembro de 2025, pp. 8–10](https://www.sioe.dgaep.gov.pt/DGAEP_SIOE_Manual%20Dados%20P%C3%BAblicos_20250919.pdf#page=11) descreve a pesquisa, a seleção de campos em «Dados gerais» e a exportação em Excel ou CSV. Entre os campos úteis estão o código SIOE, a denominação, o NIPC, o ministério ou secretaria regional, a classe, o tipo de entidade, a natureza jurídica, a área de atividade e o subsetor das contas nacionais.

O ministério ou a secretaria regional dá contexto à integração orgânica. Só se deve apresentar uma relação como tutela jurídica quando existir um campo ou uma fonte que a confirme expressamente. A estrutura atual não deve ser aplicada retroativamente a contratos antigos.

## Ensaio proposto

1. Confirmar com a DGAEP uma forma estável de obter a exportação e as condições de redistribuição, incluindo a atribuição. Registar o período, a data, os campos selecionados e o SHA-256 de cada edição.
2. Ler o código SIOE como texto, validar o NIPC com as regras de entidades coletivas e cruzá-lo por igualdade com a base do nifrs. Preservar múltiplos serviços com o mesmo NIPC. Usar a denominação só para conferência. Excluir contactos, NISS e outros campos pessoais.
3. Guardar as classificações por código SIOE e edição. Respeitar datas de vigência quando publicadas. Sem essas datas, identificar a informação como observada naquela edição.
4. Comparar duas edições. Contar códigos distintos, NIPC válidos, correspondências por variante, códigos sem NIPC, duplicados e mudanças de enquadramento. Rever manualmente os casos ambíguos antes de apresentar relações na ficha.

Não foi confirmada nesta avaliação uma interface automatizada com condições explícitas de redistribuição. Nenhum registo do SIOE entrou nas bases desta versão.
