use std::io::{self, BufRead, Write};
use std::path::Path;

use nifrs_core::query::Database;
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
                        "description": "Consulta toda a informação pública oficial sobre uma pessoa coletiva ou entidade pública portuguesa pelo seu NIF de 9 dígitos (PRR, PT2030, PT2020/MAR2020, Portal BASE, Subvenções IGF, Benefícios Fiscais AT e Estatuto Startup Portugal). Exclui pessoas singulares por RGPD.",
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
                        "description": "Pesquisa entidades coletivas e públicas portuguesas por nome (ou parte do nome) usando pesquisa full-text tolerante a acentos, devolvendo os NIFs correspondentes.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "query": {
                                    "type": "string",
                                    "description": "Termo de pesquisa (nome da empresa, associação ou entidade pública)."
                                },
                                "limit": {
                                    "type": "integer",
                                    "description": "Número máximo de resultados (predefinido: 20, máximo: 100).",
                                    "default": 20
                                }
                            },
                            "required": ["query"]
                        }
                    },
                    {
                        "name": "data_sources_status",
                        "description": "Devolve a proveniência, datas de atualização, licenças e contagem de registos de todas as fontes oficiais (dados.gov.pt e Autoridade Tributária) presentes na base de dados local do nifrs.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {}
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
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .ok_or_else(|| "Parâmetro obrigatório em falta: 'query'".to_string())?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 100) as usize;

            let hits = db
                .search_entities(query, limit)
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&hits).map_err(|e| e.to_string())
        }
        "data_sources_status" => {
            let st = db.sources_status().map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&st).map_err(|e| e.to_string())
        }
        _ => Err(format!("Ferramenta MCP desconhecida: {name}")),
    }
}
