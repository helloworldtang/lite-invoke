use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 凭证源配置（存 requests.credential_json，PRD §4.3）
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CredentialConfig {
    pub enabled: bool,
    /// folder | collection
    pub scope: String,
    pub token: TokenCfg,
    pub cookies: CookieCfg,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TokenCfg {
    pub enabled: bool,
    pub json_path: String,
    pub header_name: String,
    pub template: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CookieCfg {
    pub enabled: bool,
}

pub fn read_cred_config(v: Option<&Value>) -> Option<CredentialConfig> {
    let v = v?;
    serde_json::from_value::<CredentialConfig>(v.clone()).ok().filter(|c| c.enabled)
}

/// 点号路径 + 数组下标取值：data.items[0].token
pub fn json_path_get<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = root;
    for seg in path.split('.') {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let (name, indices) = parse_segment(seg);
        if !name.is_empty() {
            cur = cur.get(name)?;
        }
        for idx in indices {
            cur = cur.get(idx)?;
        }
    }
    Some(cur)
}

fn parse_segment(seg: &str) -> (&str, Vec<usize>) {
    match seg.find('[') {
        Some(pos) => {
            let name = &seg[..pos];
            let mut indices = Vec::new();
            let mut rest = &seg[pos..];
            while let (Some(start), Some(end)) = (rest.find('['), rest.find(']')) {
                if let Ok(idx) = rest[start + 1..end].parse::<usize>() {
                    indices.push(idx);
                }
                rest = &rest[end + 1..];
            }
            (name, indices)
        }
        None => (seg, Vec::new()),
    }
}

pub fn value_to_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// 从 set-cookie 响应头收集 "name=value; …" 串（忽略 Path/Domain 等属性）
pub fn capture_cookies(headers: &[[String; 2]]) -> Option<String> {
    let mut pairs: Vec<String> = Vec::new();
    for [k, v] in headers {
        if k.eq_ignore_ascii_case("set-cookie") {
            if let Some(pair) = v.split(';').next() {
                let pair = pair.trim();
                if pair.contains('=') && !pairs.iter().any(|p| p.eq_ignore_ascii_case(pair)) {
                    pairs.push(pair.to_string());
                }
            }
        }
    }
    if pairs.is_empty() {
        None
    } else {
        Some(pairs.join("; "))
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StoredCredential {
    pub token: Option<String>,
    pub cookies: Option<String>,
    pub host: Option<String>,
    pub obtained_at: Option<i64>,
}

/// upsert 凭证（AES-GCM 密文落 cipher 列；遗留明文 payload 列不再写入）
#[allow(clippy::too_many_arguments)]
pub fn upsert_credential(
    conn: &Connection,
    key: &crate::crypto::MasterKey,
    source_request_id: &str,
    token: Option<&str>,
    cookies: Option<&str>,
    host: Option<&str>,
) -> Result<(), rusqlite::Error> {
    let now = crate::util::now_ms();
    let payload = serde_json::json!({ "token": token, "cookies": cookies });
    let cipher = crate::crypto::encrypt(key, &payload.to_string())
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    conn.execute(
        "INSERT INTO credentials (source_request_id, token_value_enc, cookies_enc, cipher, host, obtained_at, updated_at)
         VALUES (?1, NULL, NULL, ?2, ?3, ?4, ?4)
         ON CONFLICT(source_request_id) DO UPDATE SET
           cipher = excluded.cipher, host = excluded.host, obtained_at = excluded.obtained_at, updated_at = excluded.updated_at",
        params![source_request_id, cipher, host, now],
    )?;
    Ok(())
}

/// 读取凭证：优先 cipher（解密），兼容遗留明文 payload（v2 时期数据）
pub fn get_credential(
    conn: &Connection,
    key: &crate::crypto::MasterKey,
    source_request_id: &str,
) -> Option<StoredCredential> {
    let row: Option<(Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT cipher, payload FROM credentials WHERE source_request_id = ?1",
            params![source_request_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let (cipher, legacy) = row?;
    let payload_json: Option<String> = match cipher {
        Some(c) => crate::crypto::decrypt(key, &c),
        None => legacy,
    };
    let v: Value = serde_json::from_str(&payload_json?).ok()?;
    let obtained_at: Option<i64> = conn
        .query_row(
            "SELECT obtained_at FROM credentials WHERE source_request_id = ?1",
            params![source_request_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    Some(StoredCredential {
        token: v.get("token").and_then(|t| t.as_str()).map(|s| s.to_string()),
        cookies: v.get("cookies").and_then(|t| t.as_str()).map(|s| s.to_string()),
        host: conn
            .query_row(
                "SELECT host FROM credentials WHERE source_request_id = ?1",
                params![source_request_id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten(),
        obtained_at,
    })
}

/* ---------- 注入解析（方案 A，PRD §8） ---------- */

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Injection {
    Plan {
        header: Option<(String, String)>,
        cookie: Option<String>,
        cred_host: Option<String>,
        source_name: String,
    },
    Missing {
        source_name: String,
        reason: String,
    },
    Ambiguous {
        names: Vec<String>,
    },
    None_,
}

struct ReqCtx {
    collection_id: String,
    folder_id: Option<String>,
    credential_source_id: Option<String>,
    self_cred: Option<CredentialConfig>,
}

fn request_ctx(conn: &Connection, request_id: &str) -> Result<ReqCtx, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT collection_id, folder_id, credential_source_id, credential_json FROM requests WHERE id = ?1",
    )?;
    stmt.query_row(params![request_id], |r| {
        let cj: Option<String> = r.get(3)?;
        let cfg = read_cred_config(
            cj.as_deref().and_then(|s| serde_json::from_str::<Value>(s).ok()).as_ref(),
        );
        Ok(ReqCtx {
            collection_id: r.get(0)?,
            folder_id: r.get(1)?,
            credential_source_id: r.get(2)?,
            self_cred: cfg,
        })
    })
}

fn source_plan(
    conn: &Connection,
    key: &crate::crypto::MasterKey,
    source_id: &str,
) -> Result<Injection, rusqlite::Error> {
    let mut stmt = conn.prepare("SELECT name, credential_json FROM requests WHERE id = ?1")?;
    let row = stmt
        .query_row(params![source_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })
        .optional()?;
    let Some((name, cj)) = row else {
        return Ok(Injection::None_);
    };
    let Some(cfg) = read_cred_config(cj.as_deref().and_then(|s| serde_json::from_str::<Value>(s).ok()).as_ref()) else {
        return Ok(Injection::None_);
    };
    let Some(cred) = get_credential(conn, key, source_id) else {
        return Ok(Injection::Missing {
            source_name: name,
            reason: "尚未执行登录请求，凭证为空".into(),
        });
    };

    let header = if cfg.token.enabled && cred.token.as_deref().is_some_and(|t| !t.is_empty()) {
        let token = cred.token.clone().unwrap_or_default();
        let template = if cfg.token.template.is_empty() {
            "{{token}}".to_string()
        } else {
            cfg.token.template.clone()
        };
        let hn = if cfg.token.header_name.is_empty() {
            "Authorization".to_string()
        } else {
            cfg.token.header_name.clone()
        };
        Some((hn, template.replace("{{token}}", &token)))
    } else {
        None
    };
    let cookie = if cfg.cookies.enabled {
        cred.cookies.clone()
    } else {
        None
    };
    if header.is_none() && cookie.is_none() {
        return Ok(Injection::Missing {
            source_name: name,
            reason: "凭证存在但 token/cookie 提取配置均未启用或为空".into(),
        });
    }
    Ok(Injection::Plan {
        header,
        cookie,
        cred_host: cred.host,
        source_name: name,
    })
}

/// 方案 A：显式指定 > 文件夹祖先链(scope=folder, 最近优先) > 集合唯一(scope=collection)
/// 凭证源请求自身不注入自己
pub fn resolve_for_request(
    conn: &Connection,
    key: &crate::crypto::MasterKey,
    request_id: &str,
) -> Result<Injection, rusqlite::Error> {
    let ctx = request_ctx(conn, request_id)?;
    if ctx.self_cred.is_some() {
        return Ok(Injection::None_);
    }

    // 1. 显式指定
    if let Some(src) = &ctx.credential_source_id {
        return source_plan(conn, key, src);
    }

    // 2. 文件夹祖先链
    let mut cur_folder = ctx.folder_id.clone();
    let mut guard = 0;
    while let Some(fid) = cur_folder {
        guard += 1;
        if guard > 30 {
            break;
        }
        let mut stmt = conn.prepare(
            "SELECT id, name, credential_json FROM requests WHERE folder_id = ?1 AND credential_json IS NOT NULL",
        )?;
        let cands: Vec<(String, String, String)> = stmt
            .query_map(params![fid], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?.unwrap_or_default()))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (_id, name, cj) in &cands {
            if let Some(cfg) = read_cred_config(serde_json::from_str::<Value>(cj).ok().as_ref()) {
                if cfg.scope == "folder" {
                    // 找到最近祖先的 folder 源
                    let src_inj = source_plan(conn, key, _id)?;
                    let _ = name;
                    return Ok(src_inj);
                }
            }
        }
        cur_folder = conn
            .query_row(
                "SELECT parent_id FROM folders WHERE id = ?1",
                params![fid],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
    }

    // 3. 集合级唯一
    let mut stmt = conn.prepare(
        "SELECT name, credential_json FROM requests WHERE collection_id = ?1 AND credential_json IS NOT NULL",
    )?;
    let all: Vec<(String, String)> = stmt
        .query_map(params![ctx.collection_id], |r| {
            Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default()))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut scoped: Vec<(String, CredentialConfig)> = Vec::new();
    for (name, cj) in &all {
        if let Some(cfg) = read_cred_config(serde_json::from_str::<Value>(cj).ok().as_ref()) {
            if cfg.scope == "collection" {
                scoped.push((name.clone(), cfg));
            }
        }
    }
    match scoped.len() {
        0 => Ok(Injection::None_),
        1 => {
            // 反查 id：scoped 只有 name——重新查（数据量小，可接受）
            let mut st = conn.prepare(
                "SELECT id FROM requests WHERE collection_id = ?1 AND credential_json IS NOT NULL AND name = ?2",
            )?;
            let id: String = st
                .query_row(params![ctx.collection_id, scoped[0].0], |r| r.get(0))
                .optional()?
                .unwrap_or_default();
            source_plan(conn, key, &id)
        }
        _ => Ok(Injection::Ambiguous {
            names: scoped.into_iter().map(|(n, _)| n).collect(),
        }),
    }
}

/// 注入结果 DTO（前端展示用）
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InjectionDto {
    /// plan | missing | ambiguous | none
    pub kind: String,
    pub source_name: Option<String>,
    pub header_name: Option<String>,
    pub cookie_applied: bool,
    pub reason: Option<String>,
}

impl Injection {
    pub fn to_dto(&self) -> InjectionDto {
        use Injection::*;
        match self {
            Plan { header, cookie, cred_host, source_name } => {
                let mut cookie_applied = false;
                if cookie.is_some() {
                    // host 匹配由发送层判定后改写
                    cookie_applied = cred_host.is_none();
                }
                InjectionDto {
                    kind: "plan".into(),
                    source_name: Some(source_name.clone()),
                    header_name: header.as_ref().map(|(k, _)| k.clone()),
                    cookie_applied,
                    reason: None,
                }
            }
            Missing { source_name, reason } => InjectionDto {
                kind: "missing".into(),
                source_name: Some(source_name.clone()),
                header_name: None,
                cookie_applied: false,
                reason: Some(reason.clone()),
            },
            Ambiguous { names } => InjectionDto {
                kind: "ambiguous".into(),
                source_name: None,
                header_name: None,
                cookie_applied: false,
                reason: Some(format!("多个候选凭证源：{}", names.join("、"))),
            },
            None_ => InjectionDto {
                kind: "none".into(),
                source_name: None,
                header_name: None,
                cookie_applied: false,
                reason: None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::MasterKey;
    use rusqlite::Connection;

    /* ---------- 纯函数：json_path_get ---------- */

    #[test]
    fn json_path_basic_and_array() {
        let v: Value = serde_json::json!({"data": {"items": [{"token": "abc"}, {"token": "xyz"}]}, "n": 42});
        assert_eq!(json_path_get(&v, "data.items[0].token").unwrap(), "abc");
        assert_eq!(json_path_get(&v, "data.items[1].token").unwrap(), "xyz");
        assert_eq!(json_path_get(&v, "n").unwrap(), 42);
        assert_eq!(json_path_get(&v, "data.items[2].token"), None);
        assert_eq!(json_path_get(&v, "missing.path"), None);
        assert_eq!(json_path_get(&v, ""), Some(&v)); // 空路径 = 根
    }

    #[test]
    fn value_to_string_kinds() {
        assert_eq!(value_to_string(&serde_json::json!("s")), Some("s".into()));
        assert_eq!(value_to_string(&serde_json::json!(1.5)), Some("1.5".into()));
        assert_eq!(value_to_string(&serde_json::json!(true)), None);
        assert_eq!(value_to_string(&serde_json::json!({})), None);
    }

    /* ---------- 纯函数：capture_cookies ---------- */

    #[test]
    fn capture_cookies_strips_attrs_and_dedupes() {
        let headers = [
            ["Set-Cookie".into(), "a=1; Path=/; HttpOnly".into()],
            ["Content-Type".into(), "text/html".into()],
            ["set-cookie".into(), "A=1; Domain=x.com".into()], // 大小写不敏感去重
            ["Set-Cookie".into(), "b=2".into()],
        ];
        assert_eq!(capture_cookies(&headers), Some("a=1; b=2".into()));
        assert_eq!(capture_cookies(&[]), None);
    }

    /* ---------- 纯函数：read_cred_config ---------- */

    #[test]
    fn read_cred_config_requires_enabled() {
        assert!(read_cred_config(None).is_none());
        assert!(read_cred_config(Some(&serde_json::json!({"enabled": false}))).is_none());
        let cfg = read_cred_config(Some(&serde_json::json!({
            "enabled": true, "scope": "folder",
            "token": {"enabled": true, "jsonPath": "t"}
        })));
        assert!(cfg.is_some());
        let cfg = cfg.unwrap();
        assert_eq!(cfg.token.header_name, ""); // default 由发送层兜底为 Authorization
        assert!(!cfg.cookies.enabled);
    }

    /* ---------- 注入解析（方案 A）---------- */

    fn mem_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../migrations/001_init.sql")).unwrap();
        // 与 db.rs 的 v2/v3 迁移序列一致（credentials 运行态列 + cipher 密文列）
        conn.execute_batch(
            "ALTER TABLE credentials ADD COLUMN payload TEXT;
             ALTER TABLE credentials ADD COLUMN host TEXT;
             ALTER TABLE credentials ADD COLUMN obtained_note TEXT;
             ALTER TABLE credentials ADD COLUMN cipher TEXT;",
        )
        .unwrap();
        conn
    }

    fn key() -> MasterKey {
        MasterKey([7u8; 32])
    }

    fn ins_collection(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO collections (id,name,description,created_at,updated_at) VALUES (?1,?2,?3,?4,?4)",
            params![id, "C", "", crate::util::now_ms()],
        )
        .unwrap();
    }

    fn ins_folder(conn: &Connection, id: &str, coll: &str, parent: Option<&str>) {
        conn.execute(
            "INSERT INTO folders (id,collection_id,parent_id,name,created_at,updated_at) VALUES (?1,?2,?3,'F',?4,?4)",
            params![id, coll, parent, crate::util::now_ms()],
        )
        .unwrap();
    }

    fn ins_request(
        conn: &Connection,
        id: &str,
        coll: &str,
        folder: Option<&str>,
        cred_json: Option<&str>,
        source: Option<&str>,
    ) {
        conn.execute(
            "INSERT INTO requests (id,collection_id,folder_id,name,config_json,credential_json,credential_source_id,created_at,updated_at)
             VALUES (?1,?2,?3,?4,'{}',?5,?6,?7,?7)",
            params![id, coll, folder, id, cred_json, source, crate::util::now_ms()],
        )
        .unwrap();
    }

    fn cred_cfg(scope: &str) -> String {
        serde_json::json!({
            "enabled": true, "scope": scope,
            "token": {"enabled": true, "jsonPath": "data.token", "headerName": "Authorization", "template": "Bearer {{token}}"},
            "cookies": {"enabled": false}
        })
        .to_string()
    }

    fn store_token(conn: &Connection, source_id: &str, token: &str) {
        upsert_credential(conn, &key(), source_id, Some(token), None, None).unwrap();
    }

    fn plan_header(inj: &Injection) -> Option<(String, String)> {
        if let Injection::Plan { header, .. } = inj {
            header.clone()
        } else {
            None
        }
    }

    #[test]
    fn credential_source_never_injects_itself() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        ins_request(&conn, "login", "c1", None, Some(&cred_cfg("collection")), None);
        store_token(&conn, "login", "tok");
        assert!(matches!(resolve_for_request(&conn, &key(), "login").unwrap(), Injection::None_));
    }

    #[test]
    fn explicit_source_wins_over_folder_chain() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        ins_folder(&conn, "fa", "c1", None);
        ins_folder(&conn, "fb", "c1", Some("fa"));
        ins_request(&conn, "login_a", "c1", Some("fa"), Some(&cred_cfg("folder")), None);
        ins_request(&conn, "login_b", "c1", Some("fb"), Some(&cred_cfg("folder")), None);
        ins_request(&conn, "biz", "c1", Some("fb"), None, Some("login_a"));
        store_token(&conn, "login_a", "tok-a");
        store_token(&conn, "login_b", "tok-b");

        let inj = resolve_for_request(&conn, &key(), "biz").unwrap();
        assert_eq!(plan_header(&inj), Some(("Authorization".into(), "Bearer tok-a".into())));
    }

    #[test]
    fn nearest_folder_ancestor_wins() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        ins_folder(&conn, "fa", "c1", None);
        ins_folder(&conn, "fb", "c1", Some("fa"));
        ins_request(&conn, "login_a", "c1", Some("fa"), Some(&cred_cfg("folder")), None);
        ins_request(&conn, "login_b", "c1", Some("fb"), Some(&cred_cfg("folder")), None);
        ins_request(&conn, "biz", "c1", Some("fb"), None, None);
        store_token(&conn, "login_a", "tok-a");
        store_token(&conn, "login_b", "tok-b");

        // 业务请求在 fb：最近祖先 fb 的源胜出，不是 fa 的
        let inj = resolve_for_request(&conn, &key(), "biz").unwrap();
        assert_eq!(plan_header(&inj), Some(("Authorization".into(), "Bearer tok-b".into())));
    }

    #[test]
    fn collection_scope_unique_source_applies() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        ins_folder(&conn, "fa", "c1", None);
        ins_request(&conn, "login", "c1", Some("fa"), Some(&cred_cfg("collection")), None);
        ins_request(&conn, "biz", "c1", Some("fa"), None, None);
        store_token(&conn, "login", "tok-c");

        let inj = resolve_for_request(&conn, &key(), "biz").unwrap();
        assert_eq!(plan_header(&inj), Some(("Authorization".into(), "Bearer tok-c".into())));
    }

    #[test]
    fn two_collection_sources_is_ambiguous() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        ins_request(&conn, "l1", "c1", None, Some(&cred_cfg("collection")), None);
        ins_request(&conn, "l2", "c1", None, Some(&cred_cfg("collection")), None);
        ins_request(&conn, "biz", "c1", None, None, None);
        store_token(&conn, "l1", "t1");
        store_token(&conn, "l2", "t2");

        match resolve_for_request(&conn, &key(), "biz").unwrap() {
            Injection::Ambiguous { names } => assert_eq!(names, vec!["l1".to_string(), "l2".to_string()]),
            other => panic!("期望 Ambiguous，实际 {other:?}"),
        }
    }

    #[test]
    fn no_candidates_yields_none() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        ins_request(&conn, "biz", "c1", None, None, None);
        assert!(matches!(resolve_for_request(&conn, &key(), "biz").unwrap(), Injection::None_));
    }

    #[test]
    fn missing_when_source_has_no_credential_yet() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        ins_request(&conn, "login", "c1", None, Some(&cred_cfg("collection")), None);
        ins_request(&conn, "biz", "c1", None, None, Some("login"));
        // 未执行登录：credentials 表为空

        match resolve_for_request(&conn, &key(), "biz").unwrap() {
            Injection::Missing { source_name, reason } => {
                assert_eq!(source_name, "login");
                assert!(reason.contains("尚未执行"));
            }
            other => panic!("期望 Missing，实际 {other:?}"),
        }
    }

    #[test]
    fn template_and_custom_header_applied() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        let cfg = serde_json::json!({
            "enabled": true, "scope": "collection",
            "token": {"enabled": true, "jsonPath": "t", "headerName": "X-Auth", "template": "{{token}}"},
            "cookies": {"enabled": false}
        })
        .to_string();
        ins_request(&conn, "login", "c1", None, Some(&cfg), None);
        ins_request(&conn, "biz", "c1", None, None, Some("login"));
        store_token(&conn, "login", "abc");

        let inj = resolve_for_request(&conn, &key(), "biz").unwrap();
        assert_eq!(plan_header(&inj), Some(("X-Auth".into(), "abc".into())));
    }

    /* ---------- 凭证存取 roundtrip（AES-GCM 密文列）---------- */

    #[test]
    fn credential_roundtrip_via_cipher() {
        let conn = mem_db();
        ins_collection(&conn, "c1");
        ins_request(&conn, "r1", "c1", None, None, None);
        upsert_credential(&conn, &key(), "r1", Some("tok-1"), Some("a=1; b=2"), Some("api.x.com")).unwrap();
        // 重复 upsert = 覆盖
        upsert_credential(&conn, &key(), "r1", Some("tok-2"), None, None).unwrap();

        let cred = get_credential(&conn, &key(), "r1").unwrap();
        assert_eq!(cred.token.as_deref(), Some("tok-2"));
        assert_eq!(cred.cookies, None);
        assert_eq!(cred.host, None); // 第二次 upsert 未传 host，置空

        // 密文落库：cipher 列非空，且不含明文
        let cipher: String = conn
            .query_row("SELECT cipher FROM credentials WHERE source_request_id='r1'", [], |r| r.get(0))
            .unwrap();
        assert!(!cipher.contains("tok-2"));
    }

    /* ---------- 契约测试：contracts/credential-injection.json ---------- */

    /// 期望无头 = 注入结果里没有可用 Authorization/Cookie 之外的注入头
    /// （None_ / Missing / Ambiguous / Plan{header:None} 均视为无头）
    fn has_header(inj: &Injection) -> bool {
        plan_header(inj).is_some()
    }

    /// 与 CLI（lite-invoke-cli/tests/contract.test.ts）消费同一份契约文件：
    /// 改任一侧解析实现前，先改契约文件并同步两侧测试。
    #[test]
    fn contract_credential_injection() {
        let raw = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../contracts/credential-injection.json"
        ))
        .unwrap();
        let doc: Value = serde_json::from_str(&raw).unwrap();
        for sc in doc["scenarios"].as_array().unwrap() {
            let conn = mem_db();
            ins_collection(&conn, "c1");
            for f in sc["folders"].as_array().unwrap() {
                ins_folder(&conn, f["id"].as_str().unwrap(), "c1", f["parentId"].as_str());
            }
            for r in sc["requests"].as_array().unwrap() {
                let cj = r.get("credentialConfig").map(|v| v.to_string());
                ins_request(
                    &conn,
                    r["id"].as_str().unwrap(),
                    "c1",
                    r["folderId"].as_str(),
                    cj.as_deref(),
                    r.get("credentialSourceId").and_then(|v| v.as_str()),
                );
            }
            for (sid, tok) in sc["capturedTokens"].as_object().unwrap() {
                store_token(&conn, sid, tok.as_str().unwrap());
            }
            for c in sc["cases"].as_array().unwrap() {
                let inj = resolve_for_request(&conn, &key(), c["requestId"].as_str().unwrap()).unwrap();
                let label = format!("场景 {} 用例 {}", sc["name"].as_str().unwrap(), c["requestId"].as_str().unwrap());
                if c["expected"].is_null() {
                    assert!(!has_header(&inj), "{label}：期望无头，实际 {inj:?}");
                } else {
                    let want = (
                        c["expected"]["headerName"].as_str().unwrap().to_string(),
                        c["expected"]["headerValue"].as_str().unwrap().to_string(),
                    );
                    assert_eq!(plan_header(&inj), Some(want), "{label}");
                }
            }
        }
    }
}
