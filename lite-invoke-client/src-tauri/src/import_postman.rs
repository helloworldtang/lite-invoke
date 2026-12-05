use crate::util::{next_id, now_ms};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub collection_id: String,
    pub folders: usize,
    pub requests: usize,
    pub skipped: usize,
}

pub struct Importer<'a> {
    conn: &'a rusqlite::Connection,
    result: ImportResult,
}

impl<'a> Importer<'a> {
    /// Postman auth → 集合级静态凭证源（合成一条「（导入）凭证」请求，token 预填入凭证库）
    fn import_auth(
        &mut self,
        key: &crate::crypto::MasterKey,
        collection_id: &str,
        auth: Option<&Value>,
    ) -> Result<(), String> {
        let Some(auth) = auth else { return Ok(()) };
        let Some((cfg, token)) = map_auth(auth) else {
            return Ok(()); // 不支持的 auth 类型：跳过
        };
        let rid = next_id();
        let now = now_ms();
        let name = format!(
            "（导入）凭证 - {}",
            auth.get("type").and_then(|v| v.as_str()).unwrap_or("auth")
        );
        self.conn
            .execute(
                "INSERT INTO requests (id, collection_id, folder_id, name, description, type, sort_order, config_json, credential_json, credential_source_id, created_at, updated_at)
                 VALUES (?1, ?2, NULL, ?3, '从 Postman auth 导入的静态凭证（无需发送）', 'http', 9999, '{}', ?4, NULL, ?5, ?5)",
                rusqlite::params![
                    rid,
                    collection_id,
                    name,
                    serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into()),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        crate::credential::upsert_credential(self.conn, key, &rid, Some(&token), None, None)
            .map_err(|e| e.to_string())?;
        self.result.requests += 1;
        Ok(())
    }
}

/// Postman auth 映射：bearer / basic / apikey(header)。返回（凭证配置, 静态 token）
fn map_auth(auth: &Value) -> Option<(crate::credential::CredentialConfig, String)> {
    use base64::engine::general_purpose::STANDARD as B64;
    use base64::Engine;

    let t = auth.get("type").and_then(|v| v.as_str())?;
    let find = |name: &str| -> Option<String> {
        auth.get(t)
            .and_then(|a| a.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|e| e.get("key").and_then(|k| k.as_str()) == Some(name))
            })
            .and_then(|e| e.get("value"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };
    let mut cfg = crate::credential::CredentialConfig {
        enabled: true,
        scope: "collection".into(),
        token: crate::credential::TokenCfg {
            enabled: true,
            json_path: String::new(), // 静态 token：jsonPath 留空，避免发送该源时被响应覆盖
            header_name: "Authorization".into(),
            template: "Bearer {{token}}".into(),
        },
        cookies: crate::credential::CookieCfg { enabled: false },
    };
    match t {
        "bearer" => {
            let token = find("token")?;
            Some((cfg, token))
        }
        "basic" => {
            let user = find("username")?;
            let pass = find("password")?;
            cfg.token.template = "Basic {{token}}".into();
            Some((cfg, B64.encode(format!("{user}:{pass}"))))
        }
        "apikey" => {
            let in_pos = find("in").unwrap_or_else(|| "header".into());
            if in_pos != "header" {
                return None; // query 位置的 apikey 留 P1
            }
            let name = find("key")?;
            let value = find("value")?;
            cfg.token.header_name = name;
            cfg.token.template = "{{token}}".into();
            Some((cfg, value))
        }
        _ => None,
    }
}

/// 解析 Postman Collection v2.1 JSON 并整树入库。
/// 脚本（event）、变量（variable）不导；auth（bearer/basic/apikey-header）映射为集合级静态凭证源。
pub fn import_collection(
    conn: &rusqlite::Connection,
    key: &crate::crypto::MasterKey,
    name: &str,
    root: &Value,
) -> Result<ImportResult, String> {
    let items = root
        .get("item")
        .and_then(|v| v.as_array())
        .ok_or("集合缺少 item 数组（不是有效的 Postman Collection v2.1）")?;
    let mut imp = Importer {
        conn,
        result: ImportResult::default(),
    };

    let cid = next_id();
    let now = now_ms();
    let description = read_description(root.get("description"));
    conn.execute(
        "INSERT INTO collections (id, name, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        rusqlite::params![cid, name.trim(), description, now],
    )
    .map_err(|e| e.to_string())?;
    imp.result.collection_id = cid.clone();

    imp.import_items(items, &cid, None, 0)?;
    imp.import_auth(key, &cid, root.get("auth"))?;
    Ok(imp.result)
}

impl<'a> Importer<'a> {
    fn import_items(
        &mut self,
        items: &Vec<Value>,
        collection_id: &str,
        parent_id: Option<&str>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 20 {
            return Ok(()); // 防异常深嵌套
        }
        let mut order: i64 = 0;
        for item in items {
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("未命名")
                .trim()
                .to_string();

            if item.get("item").and_then(|v| v.as_array()).is_some() {
                // 文件夹
                let fid = next_id();
                let now = now_ms();
                let desc = read_description(item.get("description"));
                self.conn
                    .execute(
                        "INSERT INTO folders (id, collection_id, parent_id, name, description, sort_order, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                        rusqlite::params![fid, collection_id, parent_id, name, desc, order, now],
                    )
                    .map_err(|e| e.to_string())?;
                self.result.folders += 1;
                let children = item.get("item").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                self.import_items(&children, collection_id, Some(&fid), depth + 1)?;
                order += 1;
            } else if let Some(req) = item.get("request") {
                let config = map_request(req);
                let rid = next_id();
                let now = now_ms();
                let desc = read_description(item.get("description"));
                let req_type = "http"; // Postman 导入统一按 HTTP；SSE/gRPC 导入留 P1
                self.conn
                    .execute(
                        "INSERT INTO requests (id, collection_id, folder_id, name, description, type, sort_order, config_json, credential_json, credential_source_id, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, NULL, ?9, ?9)",
                        rusqlite::params![
                            rid,
                            collection_id,
                            parent_id,
                            name,
                            desc,
                            req_type,
                            order,
                            serde_json::to_string(&config).unwrap_or_else(|_| "{}".into()),
                            now
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                self.result.requests += 1;
                order += 1;
            } else {
                self.result.skipped += 1;
            }
        }
        Ok(())
    }
}

fn read_description(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(o)) => o
            .get("content")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn kv_rows(arr: Option<&Value>) -> Value {
    let rows: Vec<Value> = arr
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let key = e.get("key")?.as_str()?.to_string();
                    let value = e.get("value").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let enabled = !e.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false);
                    Some(serde_json::json!({ "key": key, "value": value, "enabled": enabled, "description": "" }))
                })
                .collect()
        })
        .unwrap_or_default();
    serde_json::json!(rows)
}

/// URL：obj.raw 含完整 query 时拆行进 query 表（与 curl 导入同规则）
fn map_url(url_v: Option<&Value>) -> (String, Value) {
    let base = url_v
        .and_then(|u| u.get("raw"))
        .and_then(|r| r.as_str())
        .map(|s| s.to_string());
    let (url, query) = match (base, url_v.and_then(|u| u.get("query"))) {
        (Some(raw), Some(q)) => {
            let rows = kv_rows(Some(q));
            match raw.split_once('?') {
                Some((b, _)) if !rows.as_array().map(|a| a.is_empty()).unwrap_or(true) => {
                    (b.to_string(), rows)
                }
                _ => (raw, rows),
            }
        }
        (Some(raw), None) => (raw, serde_json::json!([])),
        (None, Some(q)) => (String::new(), kv_rows(Some(q))),
        (None, None) => (String::new(), serde_json::json!([])),
    };
    (url, query)
}

fn map_body(body_v: Option<&Value>) -> Value {
    let Some(b) = body_v else {
        return serde_json::json!({ "mode": "none", "raw": { "lang": "json", "text": "" }, "urlencoded": [], "formdata": [] });
    };
    let mode = b.get("mode").and_then(|m| m.as_str()).unwrap_or("raw");
    match mode {
        "urlencoded" => serde_json::json!({
            "mode": "urlencoded",
            "raw": { "lang": "json", "text": "" },
            "urlencoded": kv_rows(b.get("urlencoded")),
            "formdata": [],
        }),
        "formdata" => serde_json::json!({
            "mode": "formdata",
            "raw": { "lang": "json", "text": "" },
            "urlencoded": [],
            "formdata": kv_rows(b.get("formdata")),
        }),
        "raw" => {
            let text = b.get("raw").and_then(|r| r.as_str()).unwrap_or("").to_string();
            let lang = b
                .get("options")
                .and_then(|o| o.get("raw"))
                .and_then(|o| o.get("language"))
                .and_then(|l| l.as_str())
                .unwrap_or("");
            let lang = if lang == "json" { "json" } else { "text" };
            serde_json::json!({
                "mode": "raw",
                "raw": { "lang": lang, "text": text },
                "urlencoded": [],
                "formdata": [],
            })
        }
        _ => serde_json::json!({ "mode": "none", "raw": { "lang": "json", "text": "" }, "urlencoded": [], "formdata": [] }),
    }
}

fn map_request(req: &Value) -> Value {
    let method = req
        .get("method")
        .and_then(|m| m.as_str())
        .unwrap_or("GET")
        .to_uppercase();
    let (url, query) = map_url(req.get("url"));
    let headers = kv_rows(req.get("header"));
    let body = map_body(req.get("body"));
    serde_json::json!({ "method": method, "url": url, "query": query, "headers": headers, "body": body })
}
