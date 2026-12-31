use std::io::{self, BufRead, Write};
use std::path::Path;

use nifrs_core::error::NifrsError;
use nifrs_core::query::{
    Database, RankingFilter, RankingSource, SearchFilter, SearchSourceFilter, normalizar_aviso,
};
use nifrs_core::report::{ReportFormat, render_database_report};
use serde::Deserialize;
use serde_json::{Value, json};

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

/// Executa o servidor MCP (`Model Context Protocol`) sobre `stdio` (JSON-RPC 2.0 linha-a-linha).
pub fn run_mcp_stdio(db_path: &Path) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
        };

        // Notificações JSON-RPC não têm `id` e não devem devolver resposta
        let Some(id) = req.id else {
            continue;
        };

        let response = handle_request(&db, id, &req.method, &req.params);
        writeln!(out, "{response}")?;
        out.flush()?;
    }

    Ok(())
}

fn handle_request(db: &Database, id: Value, method: &str, params: &Value) -> Value {
    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "nifrs",
                    "version": nifrs_core::VERSION
                }
            }
        }),
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": [
                    {
                        "name": "lookup_nif",
                        "description": "Consulta toda a informação pública oficial sobre uma pessoa coletiva ou entidade pública portuguesa pelo seu NIF de 9 dígitos (PRR, PT2030, PT2020/MAR2020, Fundos UE diretos EU FTS, Portal BASE + Modificações + Anúncios, Subvenções IGF, Benefícios Fiscais AT, Consignação IRS/IVA AT, GLEIF LEI + grupo económico, Benchmark setorial Banco de Portugal por CAE, Finanças Municipais INE e Estatuto Startup Portugal). Exclui pessoas singulares por RGPD.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "nif": {
                                    "type": "string",
                                    "description": "NIF português de 9 dígitos de uma pessoa coletiva ou entidade pública (ex.: '501373357')."
                                },
                                "limit": {
                                    "type": "integer",
                                    "description": "Número máximo de itens detalhados por fonte (predefinido: 15, máximo: 100).",
                                    "default": 15
                                }
                            },
                            "required": ["nif"]
                        }
                    },
                    {
                        "name": "search_entities",
                        "description": "Pesquisa entidades coletivas e públicas portuguesas por nome (full-text tolerante a acentos) e/ou filtros estruturados (sede, cae, cpv, pme, startup, fonte), devolvendo os NIFs correspondentes.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "query": {
                                    "type": "string",
                                    "description": "Termo de pesquisa opcional (nome da empresa, associação ou entidade pública)."
                                },
                                "sede": {
                                    "type": "string",
                                    "description": "Filtro por sede (contém). Para freguesias, nome exato ou NIF do município."
                                },
                                "cpv":{"type":"string","description":"Prefixo CPV ou descrição da categoria de fornecimento BASE."},
                                "cae": {
                                    "type": "string",
                                    "description": "Filtro opcional por prefixo de código CAE."
                                },
                                "pme": {
                                    "type": "boolean",
                                    "description": "Filtro opcional por estatuto PME (true/false)."
                                },
                                "startup": {
                                    "type": "boolean",
                                    "description": "Se true, devolve apenas empresas com Estatuto Startup Portugal."
                                },
                                "fonte": {
                                    "type": "string",
                                    "description": "Filtro opcional por presença numa fonte oficial: prr, pt2030, pt2020, eu-fts, base, base-mod, base-anuncios, igf, bf, startup, consignacao, gleif, municipios, freguesias, base-convites."
                                },
                                "limit": {
                                    "type": "integer",
                                    "description": "Número máximo de resultados (predefinido: 20, máximo: 200).",
                                    "default": 20
                                }
                            }
                        }
                    },
                    {
                        "name": "analyze_entity",
                        "description": "Calcula indicadores de contratação pública no Portal BASE (% ajustes diretos, consultas prévias, concursos, variação média vs preço base, média de concorrentes, taxa de modificações, concentração Top-1/Top-3), indicadores objetivos de padrões contratuais (ajustes diretos sucessivos acima dos limiares CCP, derrapagens relevantes em modificações, concursos com 1 concorrente e concentrações elevadas), árvore de grupo económico (GLEIF Level 2), benchmark financeiro setorial por CAE (Banco de Portugal / BPstat) e a rede de principais parceiros (BASE, consórcios PRR/PT2030/PT2020/EU FTS e concedentes IGF).",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "nif": {
                                    "type": "string",
                                    "description": "NIF português de 9 dígitos de uma pessoa coletiva ou entidade pública."
                                },
                                "top": {
                                    "type": "integer",
                                    "description": "Número máximo de parceiros devolvidos por categoria (predefinido: 10, máximo: 50).",
                                    "default": 10
                                }
                            },
                            "required": ["nif"]
                        }
                    },
                    {
                        "name": "compare_entities",
                        "description": "Compara entre 2 e 10 entidades coletivas ou públicas portuguesas lado-a-lado através de todas as fontes oficiais (PRR, PT2030, PT2020, Fundos UE FTS, Portal BASE, Modificações, Anúncios, IGF, Benefícios Fiscais AT, Consignação IRS/IVA e Startup Portugal).",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "cobertura": {
                                    "type":"boolean",
                                    "description":"Inclui contagens de montantes em falta nos anúncios do BASE e nos fundos EU FTS.",
                                    "default":false
                                },
                                "nifs": {
                                    "type": "array",
                                    "items": { "type": "string" },
                                    "minItems": 2,
                                    "maxItems": 10,
                                    "description": "Lista de 2 a 10 NIFs portugueses de pessoas coletivas/públicas."
                                }
                            },
                            "required": ["nifs"]
                        }
                    },
                    {
                        "name": "convert_ine_cae",
                        "description": "A pedido explícito, consulta no INE a designação e correspondências entre as revisões 3 e 4 de uma subclasse CAE.",
                        "inputSchema":{"type":"object","properties":{"cae":{"type":"string","pattern":"^[0-9]{5}$"},"revisao":{"type":"integer","enum":[3,4]}},"required":["cae","revisao"]}
                    },
                    {
                        "name": "lookup_ine_cae",
                        "description": "Apenas a pedido explícito. Envia um NIF coletivo ao WebInq do INE e devolve nome, CAE Rev. 4 e designação sem gravar os dados. Para efeitos legais, consultar o SICAE.",
                        "inputSchema":{"type":"object","properties":{"nif":{"type":"string"}},"required":["nif"]}
                    },
                    {
                        "name": "validate_vat_vies",
                        "description": "Valida em tempo real (opt-in, via rede) se um NIF português coletivo ou público tem número de IVA intracomunitário ativo no serviço oficial EU VIES da Comissão Europeia. Não persiste no SQLite e rejeita pessoas singulares por RGPD.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "nif": {
                                    "type": "string",
                                    "description": "NIF português de 9 dígitos de uma pessoa coletiva ou entidade pública (ex.: '500100144')."
                                }
                            },
                            "required": ["nif"]
                        }
                    },
                    {
                        "name":"entity_indicators",
                        "description":"Contratos por ano e papel, mediana até à primeira assinatura, ACSS, CORDIS, TED e importações locais quando disponíveis.",
                        "inputSchema":{"type":"object","properties":{"nif":{"type":"string"}},"required":["nif"]}
                    },
                    {
                        "name":"entity_market",
                        "description":"Concentração anual dos contratos BASE por contraparte e comparação com entidades de valor semelhante na mesma categoria CPV.",
                        "inputSchema":{"type":"object","properties":{
                            "nif":{"type":"string"},
                            "cpv":{"type":"string","description":"Categoria CPV com 2 a 8 algarismos (ex.: '336'). Por omissão, usa em cada papel o grupo com mais valor e pelo menos três contratos."}
                        },"required":["nif"]}
                    },
                    {
                        "name": "database_diagnostics",
                        "description": "Verifica localmente o esquema, as contagens e o índice FTS5. Inclui os avisos de cobertura.",
                        "inputSchema": {"type":"object", "properties":{}, "additionalProperties": false}
                    },
                    {
                        "name": "data_sources_status",
                        "description": "Devolve a proveniência, as datas de atualização, as licenças e as contagens das fontes oficiais, incluindo a cobertura dos indicadores públicos quando disponíveis.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {}
                        }
                    },
                    {
                        "name": "top_entities",
                        "description": "Devolve rankings agregados de entidades coletivas e públicas por fonte oficial (bf, base, base-mod, base-anuncios, prr, pt2030, pt2020, eu-fts, igf), com filtros opcionais por ano, imposto, papel, sede, CAE, PME e estatuto Startup.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "fonte": {
                                    "type": "string",
                                    "description": "Fonte a agregar: 'bf', 'base', 'base-mod' (derrapagens), 'base-anuncios', 'prr', 'pt2030', 'pt2020', 'eu-fts' ou 'igf'."
                                },
                                "ano": {
                                    "type": "integer",
                                    "description": "Ano opcional (para bf, base, base-mod, base-anuncios, eu-fts, igf)."
                                },
                                "imposto": {
                                    "type": "string",
                                    "description": "Imposto opcional para 'bf' (IRC, IEC, ISV, IMT, IS, IUC, IVA, IMI)."
                                },
                                "papel": {
                                    "type": "string",
                                    "description": "Papel opcional (ex.: 'adjudicatario'/'adjudicante' em base/base-mod, 'recebidas'/'concedidas' em igf)."
                                },
                                "sede": {
                                    "type": "string",
                                    "description": "Filtro opcional por sede/município (contém)."
                                },
                                "cae": {
                                    "type": "string",
                                    "description": "Filtro opcional por prefixo de código CAE."
                                },
                                "pme": {
                                    "type": "boolean",
                                    "description": "Filtrar por estatuto PME (true/false)."
                                },
                                "startup": {
                                    "type": "boolean",
                                    "description": "Se true, inclui apenas empresas com Estatuto Startup Portugal."
                                },
                                "limit": {
                                    "type": "integer",
                                    "description": "Número máximo de entidades no ranking (predefinido: 20, máximo: 200).",
                                    "default": 20
                                }
                            },
                            "required": ["fonte"]
                        }
                    },
                    {
                        "name": "generate_entity_report",
                        "description": "Gera um dossiê completo exportável para uma pessoa coletiva ou entidade pública portuguesa em formato Markdown ('md') ou HTML autónomo imprimível em PDF ('html'), consolidando todas as fontes oficiais, indicadores objetivos de contratação BASE, grupo económico GLEIF, benchmark BdP e finanças municipais.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "nif": {
                                    "type": "string",
                                    "description": "NIF português de 9 dígitos de uma pessoa coletiva ou entidade pública."
                                },
                                "format": {
                                    "type": "string",
                                    "enum": ["md", "html"],
                                    "description": "Formato do relatório: 'md' (Markdown, predefinido) ou 'html' (HTML autónomo imprimível).",
                                    "default": "md"
                                },
                                "limit": {
                                    "type": "integer",
                                    "description": "Máximo de registos detalhados por fonte (predefinido: 15, máximo: 100).",
                                    "default": 15
                                }
                            },
                            "required": ["nif"]
                        }
                    },
                    {
                        "name": "sector_summary",
                        "description": "Inclui os indicadores nacionais anuais do INE (CAE Rev. 3), separados da cobertura local. Análise agregada por setor económico (prefixo CAE de 2 a 5 dígitos, ex.: '62', '620', '11071'): total de entidades, PME, startups, contratação BASE, fundos PRR/PT2030/EU FTS, benefícios fiscais AT, subvenções IGF, top sedes, top entidades e benchmark financeiro oficial do Banco de Portugal (BPstat). Se 'cae' for omitido, lista as maiores divisões CAE.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "cae": {
                                    "type": "string",
                                    "description": "Prefixo de código CAE (2 a 5 dígitos). Opcional: omitir para listar as maiores divisões CAE."
                                },
                                "top": {
                                    "type": "integer",
                                    "description": "Número máximo de entidades ou divisões devolvidas (predefinido: 15, máximo: 50).",
                                    "default": 15
                                }
                            }
                        }
                    },
                    {
                        "name": "funding_operation",
                        "description": "Consulta uma operação do Portugal 2030, PRR, Portugal 2020 ou MAR 2020 pelo código completo. Distingue o apoio global dos valores individuais, os papéis no PRR e as quotas estimadas do Portugal 2020 e MAR 2020. As entidades identificadas podem representar só parte do financiamento.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "codigo": {"type":"string","description":"Código exato da operação ou projeto, como COMPETE2030-FEDER-03125600."}
                            },
                            "required":["codigo"]
                        }
                    },
                    {
                        "name": "funding_call",
                        "description": "Histórico das operações aprovadas num aviso do Portugal 2030 ou do PRR: fundo aprovado e pago, fundo habitual por operação, notas das aprovadas, atividades, entidades com mais apoio e avisos relacionados. Com texto, pesquisa avisos. Sem texto, lista os mais recentes. A fonte não indica que avisos estão abertos nem as candidaturas recusadas, por isso não permite calcular taxas de aprovação. A nota mais baixa não é a nota de corte. No PRR, a designação é a do investimento.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "aviso": {
                                    "type": "string",
                                    "description": "Código do aviso (ex.: 'MPr-2024-2' ou '01/C05-i14.01/2025') ou texto a procurar no código e na designação (ex.: 'inovação produtiva')."
                                },
                                "limit": {
                                    "type": "integer",
                                    "description": "Número máximo de entidades do aviso ou de avisos encontrados (predefinido: 10, máximo: 200).",
                                    "default": 10
                                }
                            }
                        }
                    },
                    {
                        "name": "planned_funding_calls",
                        "description": "Pesquisa o Plano Anual de Avisos do Portugal 2030, incluindo previsões sem histórico. As datas são indicativas e não confirmam candidaturas abertas. Cada aviso anterior tem a sua mediana por operação e até três beneficiários. Confirma as sugestões e consulta o retrato pelo código em funding_call.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "aviso": {
                                    "type": "string",
                                    "description": "ID do plano ou termos como tema, programa, região ou tipo de beneficiário."
                                },
                                "desde": {
                                    "type": "string",
                                    "description": "Data de início prevista mínima, inclusive (AAAA-MM-DD)."
                                },
                                "beneficiario": {
                                    "type": "string",
                                    "description": "NIF coletivo. Mostra apenas participações desse NIF em edições com a mesma designação e os mesmos programas. Os totais referem-se à edição. Não determina elegibilidade."
                                },
                                "limit": {
                                    "type": "integer",
                                    "description": "Número máximo de previsões a devolver (máximo 200).",
                                    "default": 10
                                }
                            }
                        }
                    },
                    {
                        "name": "region_summary",
                        "description": "Análise agregada por concelho/sede (ex.: 'Lisboa', 'Porto', 'Braga'): total de entidades, PME, startups, contratação BASE, fundos PRR/PT2030/EU FTS, benefícios fiscais AT, subvenções IGF, principais divisões CAE, top entidades e Finanças Municipais do INE do respetivo município. Se 'sede' for omitido, lista os maiores concelhos.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "sede": {
                                    "type": "string",
                                    "description": "Nome do concelho ou sede (insensível a acentos). Opcional: omitir para listar os maiores concelhos."
                                },
                                "top": {
                                    "type": "integer",
                                    "description": "Número máximo de entidades ou concelhos devolvidos (predefinido: 15, máximo: 50).",
                                    "default": 15
                                }
                            }
                        }
                    }
                ]
            }
        }),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let tool_res = call_tool(db, name, &args);
            match tool_res {
                Ok(text) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [
                            { "type": "text", "text": text }
                        ],
                        "isError": false
                    }
                }),
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [
                            { "type": "text", "text": msg }
                        ],
                        "isError": true
                    }
                }),
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {method}")
            }
        }),
    }
}

fn call_tool(db: &Database, name: &str, args: &Value) -> Result<String, String> {
    match name {
        "lookup_nif" => {
            let nif = args
                .get("nif")
                .and_then(Value::as_str)
                .ok_or_else(|| "Parâmetro obrigatório em falta: 'nif'".to_string())?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(15)
                .clamp(1, 100) as usize;

            match db.lookup_nif(nif, limit).map_err(|e| e.to_string())? {
                Some(profile) => serde_json::to_string_pretty(&profile).map_err(|e| e.to_string()),
                None => Ok(json!({ "found": false, "nif": nif }).to_string()),
            }
        }
        "search_entities" => {
            let query = optional_str(args, "query")?;
            let sede = optional_str(args, "sede")?;
            let cae = optional_str(args, "cae")?;
            let cpv = optional_str(args, "cpv")?;
            let pme = optional_bool(args, "pme")?;
            let only_startup = optional_bool(args, "startup")?.unwrap_or(false);
            let fonte = match optional_str(args, "fonte")? {
                Some(raw) if !raw.trim().is_empty() => Some(
                    SearchSourceFilter::parse(&raw).ok_or_else(|| {
                        format!(
                            "Fonte inválida '{raw}'. Valores válidos: prr, pt2030, pt2020, eu-fts, base, base-mod, base-anuncios, igf, bf, startup, consignacao, gleif, municipios, freguesias, base-convites"
                        )
                    })?,
                ),
                _ => None,
            };
            let has_q = query
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty());
            let has_f = sede
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty())
                || cae.as_deref().map(str::trim).is_some_and(|s| !s.is_empty())
                || cpv.as_deref().is_some_and(|s| !s.trim().is_empty())
                || pme.is_some()
                || only_startup
                || fonte.is_some();
            if !has_q && !has_f {
                return Err(
                    "Indica 'query' ou pelo menos um filtro (sede, cae, cpv, pme, startup, fonte)."
                        .to_string(),
                );
            }
            let limit = optional_u64(args, "limit")?.unwrap_or(20).clamp(1, 200) as usize;

            let hits = db
                .search_entities_filtered(&SearchFilter {
                    cpv,
                    query,
                    sede,
                    cae,
                    pme,
                    only_startup,
                    fonte,
                    limit,
                })
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&hits).map_err(|e| e.to_string())
        }
        "analyze_entity" => {
            let nif = args
                .get("nif")
                .and_then(Value::as_str)
                .ok_or_else(|| "Parâmetro obrigatório em falta ou inválido: 'nif'".to_string())?;
            let top = optional_u64(args, "top")?.unwrap_or(10).clamp(1, 50) as usize;
            match db.entity_analytics(nif, top).map_err(|e| e.to_string())? {
                Some(report) => serde_json::to_string_pretty(&report).map_err(|e| e.to_string()),
                None => Ok(json!({ "found": false, "nif": nif }).to_string()),
            }
        }
        "compare_entities" => {
            let arr = args.get("nifs").and_then(Value::as_array).ok_or_else(|| {
                "Parâmetro obrigatório inválido: 'nifs' deve ser um array de strings".to_string()
            })?;
            let mut nifs = Vec::with_capacity(arr.len());
            for item in arr {
                let s = item
                    .as_str()
                    .ok_or_else(|| "Cada elemento de 'nifs' deve ser uma string".to_string())?;
                nifs.push(s.to_string());
            }
            let coverage = optional_bool(args, "cobertura")?.unwrap_or(false);
            let res = db
                .compare_with_coverage(&nifs, coverage)
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
        }
        "convert_ine_cae" => {
            let code = args
                .get("cae")
                .and_then(Value::as_str)
                .ok_or("Indica o CAE.")?;
            let rev = args
                .get("revisao")
                .and_then(Value::as_u64)
                .and_then(|v| u8::try_from(v).ok())
                .ok_or("Indica a revisão de origem.")?;
            let res = nifrs_core::ine_cae::converter(code, rev).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
        }
        "lookup_ine_cae" => {
            let nif = args
                .get("nif")
                .and_then(Value::as_str)
                .ok_or("Indica o NIF.")?;
            let res = nifrs_core::ine_cae::consultar(nif).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
        }
        "validate_vat_vies" => {
            let nif = args
                .get("nif")
                .and_then(Value::as_str)
                .ok_or_else(|| "Parâmetro obrigatório em falta ou inválido: 'nif'".to_string())?;
            let res = nifrs_core::vies::check_pt_vat(nif).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
        }
        "entity_indicators" => {
            let nif = args
                .get("nif")
                .and_then(Value::as_str)
                .ok_or("Indica o NIF.")?;
            found(db.indicators(nif), nif)
        }
        "entity_market" => {
            let nif = args
                .get("nif")
                .and_then(Value::as_str)
                .ok_or("Indica o NIF.")?;
            let cpv = match args.get("cpv") {
                None | Some(Value::Null) => None,
                Some(value) => Some(value.as_str().ok_or("Indica o código CPV como texto.")?),
            };
            found(db.market(nif, cpv), nif)
        }
        "database_diagnostics" => {
            let report = db.diagnose(false).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
        }
        "data_sources_status" => {
            let st = db.status_report().map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&st).map_err(|e| e.to_string())
        }
        "top_entities" => {
            let fonte_raw = args
                .get("fonte")
                .and_then(Value::as_str)
                .ok_or_else(|| "Parâmetro obrigatório em falta ou inválido: 'fonte'".to_string())?;
            let source = RankingSource::parse(fonte_raw).ok_or_else(|| {
                format!(
                    "Fonte inválida '{fonte_raw}'. Valores válidos: bf, base, base-mod, base-anuncios, prr, pt2030, pt2020, eu-fts, igf"
                )
            })?;
            let filter = RankingFilter {
                source,
                ano: optional_i64(args, "ano")?,
                imposto: optional_str(args, "imposto")?,
                papel: optional_str(args, "papel")?,
                sede: optional_str(args, "sede")?,
                cae: optional_str(args, "cae")?,
                pme: optional_bool(args, "pme")?,
                only_startup: optional_bool(args, "startup")?.unwrap_or(false),
                limit: optional_u64(args, "limit")?.unwrap_or(20).clamp(1, 200) as usize,
            };
            let res = db.top_entities(&filter).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
        }
        "generate_entity_report" => {
            let nif = args
                .get("nif")
                .and_then(Value::as_str)
                .ok_or_else(|| "Parâmetro obrigatório em falta ou inválido: 'nif'".to_string())?;
            let fmt_raw = optional_str(args, "format")?.unwrap_or_else(|| "md".to_string());
            let fmt = ReportFormat::parse(&fmt_raw).map_err(|e| e.to_string())?;
            let limit = optional_u64(args, "limit")?.unwrap_or(15).clamp(1, 100) as usize;
            match db.lookup_nif(nif, limit).map_err(|e| e.to_string())? {
                Some(profile) => Ok(render_database_report(db, &profile, fmt)),
                None => Err(format!("Nenhum registo encontrado para o NIF {nif}")),
            }
        }
        "sector_summary" => {
            let cae = optional_str(args, "cae")?;
            let top = optional_u64(args, "top")?.unwrap_or(15).clamp(1, 50) as usize;
            match cae.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(prefix) => {
                    let res = db.sector_summary(prefix, top).map_err(|e| e.to_string())?;
                    serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
                }
                None => {
                    let res = db.list_sectors(top).map_err(|e| e.to_string())?;
                    serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
                }
            }
        }
        "planned_funding_calls" => {
            let text = optional_str(args, "aviso")?.filter(|t| !t.trim().is_empty());
            let desde = optional_str(args, "desde")?;
            let beneficiario = optional_str(args, "beneficiario")?;
            let limit = optional_u64(args, "limit")?.unwrap_or(10).clamp(1, 200) as usize;
            let plan = db
                .avisos_previstos_com_beneficiarios(
                    text.as_deref(),
                    desde.as_deref(),
                    limit,
                    beneficiario.as_deref().into(),
                )
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())
        }
        "funding_operation" => {
            let code = optional_str(args, "codigo")?.ok_or("Falta o argumento 'codigo'.")?;
            match db.operacao(&code).map_err(|e| e.to_string())? {
                Some(operation) => {
                    serde_json::to_string_pretty(&operation).map_err(|e| e.to_string())
                }
                None => Ok(json!({"found":false,"operacao":code.trim()}).to_string()),
            }
        }
        "funding_call" => {
            let text = optional_str(args, "aviso")?.filter(|t| !t.trim().is_empty());
            let limit = optional_u64(args, "limit")?.unwrap_or(10).clamp(1, 200) as usize;
            let Some(code) = text.as_deref().filter(|t| normalizar_aviso(t).is_some()) else {
                let res = db
                    .pesquisar_avisos(text.as_deref(), limit)
                    .map_err(|e| e.to_string())?;
                return serde_json::to_string_pretty(&res).map_err(|e| e.to_string());
            };
            match db.aviso(code, limit).map_err(|e| e.to_string())? {
                Some(report) => serde_json::to_string_pretty(&report).map_err(|e| e.to_string()),
                None => Ok(json!({ "found": false, "aviso": code.trim() }).to_string()),
            }
        }
        "region_summary" => {
            let sede = optional_str(args, "sede")?;
            let top = optional_u64(args, "top")?.unwrap_or(15).clamp(1, 50) as usize;
            match sede.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(name) => {
                    let res = db.region_summary(name, top).map_err(|e| e.to_string())?;
                    serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
                }
                None => {
                    let res = db.list_regions(top).map_err(|e| e.to_string())?;
                    serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
                }
            }
        }
        _ => Err(format!("Ferramenta MCP desconhecida: {name}")),
    }
}

fn found<T: serde::Serialize>(
    result: nifrs_core::error::Result<T>,
    nif: &str,
) -> Result<String, String> {
    match result {
        Ok(report) => serde_json::to_string_pretty(&report).map_err(|e| e.to_string()),
        Err(NifrsError::EntityNotFound) => Ok(json!({ "found": false, "nif": nif }).to_string()),
        Err(e) => Err(e.to_string()),
    }
}

fn optional_i64(args: &Value, key: &str) -> Result<Option<i64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("Parâmetro '{key}' deve ser um número inteiro")),
    }
}

fn optional_u64(args: &Value, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("Parâmetro '{key}' deve ser um inteiro positivo")),
    }
}

fn optional_str(args: &Value, key: &str) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| format!("Parâmetro '{key}' deve ser uma string")),
    }
}

fn optional_bool(args: &Value, key: &str) -> Result<Option<bool>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_bool()
            .map(Some)
            .ok_or_else(|| format!("Parâmetro '{key}' deve ser booleano (true/false)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn create_test_db(path: &Path) {
        let conn = rusqlite::Connection::open(path).unwrap();
        nifrs_core::schema::init_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO entidades (nif, kind, nome_principal)
                 VALUES ('506811913', 'pessoa_coletiva', 'Teste');
             INSERT INTO fontes_sync VALUES ('startup','','','','','','2026-01-01',NULL,1,1,0,0,'');
             INSERT INTO fontes_sync VALUES ('pt2030_plano','','','','','','2026-01-01',NULL,1,1,0,0,'');
             INSERT INTO pt2030_plano (id, designacao, programa) VALUES ('12','Teste','CENTRO2030');
             INSERT INTO pt2030_operacoes (codigo_operacao, aviso_codigo, fundo_aprovado)
                 VALUES ('O-1', 'MPr-2024-2', 100);",
        )
        .unwrap();
        nifrs_core::schema::finalize_canonical_and_fts(&conn).unwrap();
    }

    #[test]
    fn listed_tools_match_the_contract_and_handle_calls() {
        let dir = std::env::temp_dir().join(format!("nifrs-mcp-{}", getrandom::u64().unwrap()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.sqlite");
        create_test_db(&path);
        let db = Database::open_readonly(&path).unwrap();

        let spec: Value = serde_json::from_str(include_str!("openapi.json")).unwrap();
        let mut expected: BTreeSet<_> = spec["x-mcp"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        // O relatório é a única ferramenta que devolve texto em vez de JSON.
        assert!(expected.insert("generate_entity_report"));
        let list = handle_request(&db, json!(1), "tools/list", &json!({}));
        for tool in list["result"]["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            assert!(
                expected.remove(name),
                "Ferramenta inesperada ou repetida: {name}"
            );
            let args = match name {
                "lookup_nif"
                | "analyze_entity"
                | "entity_indicators"
                | "entity_market"
                | "generate_entity_report" => json!({"nif": "506811913"}),
                "compare_entities" => json!({"nifs": ["506811913", "500391670"]}),
                "search_entities" => json!({"query": "Teste"}),
                "top_entities" => json!({"fonte": "base"}),
                "funding_operation" => json!({"codigo": "O-1"}),
                _ => json!({}),
            };
            let params = json!({"name": name, "arguments": args});
            let reply = handle_request(&db, json!(2), "tools/call", &params);
            let result = &reply["result"];
            let text = result["content"][0]["text"].as_str().unwrap();
            // Sem argumentos, as ferramentas externas validam o pedido antes de usar a rede.
            let missing = match name {
                "convert_ine_cae" => Some("cae"),
                "lookup_ine_cae" | "validate_vat_vies" => Some("nif"),
                _ => None,
            };
            assert_eq!(result["isError"], missing.is_some(), "{name}: {text}");
            if let Some(field) = missing {
                let mut words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
                assert!(
                    words.any(|word| word.eq_ignore_ascii_case(field)),
                    "{name}: {text}"
                );
            } else if name == "generate_entity_report" {
                assert!(text.contains("506811913"));
            } else {
                let value: Value =
                    serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
                match name {
                    "lookup_nif" => assert_eq!(value["nome_principal"], "Teste"),
                    "search_entities" => assert_eq!(value[0]["nif"], "506811913"),
                    "funding_operation" => assert_eq!(value["codigo"], "O-1"),
                    "funding_call" => assert_eq!(value["avisos"][0]["codigo"], "MPr-2024-2"),
                    "planned_funding_calls" => assert_eq!(value["avisos"][0]["id"], "12"),
                    _ => {}
                }
            }
        }
        assert!(expected.is_empty(), "Ferramentas em falta: {expected:?}");
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_invalid_mcp_filter_types() {
        let bad = json!({ "ano": "2025", "pme": "true", "limit": -5 });
        assert!(optional_i64(&bad, "ano").is_err());
        assert!(optional_bool(&bad, "pme").is_err());
        assert!(optional_u64(&bad, "limit").is_err());

        let good = json!({ "ano": 2025, "pme": true, "limit": 10 });
        assert_eq!(optional_i64(&good, "ano").unwrap(), Some(2025));
        assert_eq!(optional_bool(&good, "pme").unwrap(), Some(true));
        assert_eq!(optional_u64(&good, "limit").unwrap(), Some(10));
    }
}
