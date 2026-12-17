use crate::commands::{AppError, CmdResult};
use crate::crypto;
use crate::db::Db;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::State;
use crate::util::now_ms;

const SETTING_SESSION: &str = "cloud.session.cipher";
const SETTING_USER: &str = "cloud.user.info";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CloudSession {
    pub username: String,
    pub sub: String,
    pub auth_base: String,
    pub obtained_at: i64,
}

fn settings_set_inner(conn: &Connection, k: &str, v: &str) {
    let _ = conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![k, v],
    );
}

fn settings_get_inner(conn: &Connection, k: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", params![k], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
}

use rusqlite::OptionalExtension;

/// 账号密码登录（AuthKeystone password grant，公开客户端），token 加密落库
#[tauri::command]
pub async fn cloud_login(
    db: State<'_, Db>,
    key: State<'_, crate::crypto::MasterKey>,
    auth_base: String,
    client_id: String,
    username: String,
    password: String,
) -> CmdResult<CloudSession> {
    let base = auth_base.trim().trim_end_matches('/').to_string();
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}/oauth/token"))
        .form(&[
            ("grant_type", "password"),
            ("client_id", client_id.as_str()),
            ("username", username.as_str()),
            ("password", password.as_str()),
        ])
        .send()
        .await
        .map_err(|e| AppError::Other(format!("网络请求失败：{e}")))?;
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Other(format!("响应解析失败：{e}")))?;
    let access = v
        .get("access_token")
        .and_then(|t| t.as_str())
        .ok_or_else(|| {
            AppError::Other(format!(
                "登录失败：{}",
                v.get("error_description")
                    .and_then(|d| d.as_str())
                    .unwrap_or("未知错误（检查账号密码或 auth 服务配置）")
            ))
        })?
        .to_string();
    let refresh = v
        .get("refresh_token")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();

    // userinfo 取用户身份（sub 做主键）
    let (sub, uname) = match client
        .get(format!("{base}/api/userinfo"))
        .bearer_auth(&access)
        .send()
        .await
    {
        Ok(r) => {
            let j: serde_json::Value = r.json().await.unwrap_or_default();
            (
                j.get("sub").and_then(|s| s.as_str()).unwrap_or("").to_string(),
                j.get("preferred_username")
                    .and_then(|s| s.as_str())
                    .unwrap_or(username.as_str())
                    .to_string(),
            )
        }
        Err(_) => (String::new(), username.clone()),
    };

    let session = json!({
        "access": access, "refresh": refresh, "sub": sub,
        "username": uname, "obtained_at": now_ms(), "auth_base": base,
        "client_id": client_id,
    });
    let cipher =
        crypto::encrypt(key.inner(), &session.to_string()).map_err(AppError::Other)?;
    {
        let conn = db.0.lock().unwrap();
        settings_set_inner(&conn, SETTING_SESSION, &cipher);
        settings_set_inner(
            &conn,
            SETTING_USER,
            &json!({ "username": uname, "sub": sub }).to_string(),
        );
    }
    Ok(CloudSession { username: uname, sub, auth_base: base, obtained_at: now_ms() })
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredSession {
    access: String,
    refresh: String,
    sub: String,
    username: String,
    obtained_at: i64,
    auth_base: String,
    /// 刷新令牌时要带；老会话没有该字段时用默认 client
    client_id: String,
}

fn read_session(conn: &Connection, key: &crypto::MasterKey) -> Option<StoredSession> {
    let cipher = settings_get_inner(conn, SETTING_SESSION)?;
    let raw = crypto::decrypt(key, &cipher)?;
    serde_json::from_str(&raw).ok()
}

/// 当前会话（不含 token 明文）
#[tauri::command]
pub fn cloud_session_get(
    db: State<Db>,
    key: State<'_, crypto::MasterKey>,
) -> CmdResult<Option<CloudSession>> {
    let conn = db.0.lock().unwrap();
    Ok(read_session(&conn, key.inner()).map(|s| CloudSession {
        username: s.username,
        sub: s.sub,
        auth_base: s.auth_base,
        obtained_at: s.obtained_at,
    }))
}

/// 设备码流：申请 device_code（浏览器完成登录，支持微信/账密/TOTP）
#[tauri::command]
pub async fn cloud_device_start(auth_base: String, client_id: String) -> CmdResult<serde_json::Value> {
    let base = auth_base.trim().trim_end_matches('/').to_string();
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}/oauth/device/authorize"))
        .form(&[("client_id", client_id.as_str()), ("scope", "openid profile email")])
        .send()
        .await
        .map_err(|e| AppError::Other(format!("网络请求失败：{e}")))?;
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Other(format!("响应解析失败：{e}")))?;
    if v.get("device_code").is_none() {
        return Err(AppError::Other(format!(
            "设备码申请失败：{}",
            v.get("error_description").and_then(|d| d.as_str()).unwrap_or("未知错误")
        )));
    }
    Ok(v)
}

/// 设备码轮询（单次）：pending / ok（会话已加密落库）/ error
#[tauri::command]
pub async fn cloud_device_poll(
    db: State<'_, Db>,
    key: State<'_, crypto::MasterKey>,
    auth_base: String,
    client_id: String,
    device_code: String,
) -> CmdResult<serde_json::Value> {
    let base = auth_base.trim().trim_end_matches('/').to_string();
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}/oauth/token"))
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", client_id.as_str()),
            ("device_code", device_code.as_str()),
        ])
        .send()
        .await
        .map_err(|e| AppError::Other(format!("网络请求失败：{e}")))?;
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Other(format!("响应解析失败：{e}")))?;
    let err = v.get("error").and_then(|e| e.as_str()).unwrap_or("");
    if err == "authorization_pending" || err == "slow_down" {
        return Ok(json!({ "state": "pending" }));
    }
    let Some(access) = v.get("access_token").and_then(|t| t.as_str()) else {
        return Ok(json!({
            "state": "error",
            "message": v.get("error_description").and_then(|d| d.as_str()).unwrap_or("登录未完成"),
        }));
    };
    let access = access.to_string();
    let refresh = v.get("refresh_token").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let (sub, uname) = match client
        .get(format!("{base}/api/userinfo"))
        .bearer_auth(&access)
        .send()
        .await
    {
        Ok(r) => {
            let j: serde_json::Value = r.json().await.unwrap_or_default();
            (
                j.get("sub").and_then(|s| s.as_str()).unwrap_or("").to_string(),
                j.get("preferred_username").and_then(|s| s.as_str()).unwrap_or("user").to_string(),
            )
        }
        Err(_) => (String::new(), "user".into()),
    };
    let session = json!({
        "access": access, "refresh": refresh, "sub": sub,
        "username": uname, "obtained_at": now_ms(), "auth_base": base,
        "client_id": client_id,
    });
    let cipher = crypto::encrypt(key.inner(), &session.to_string()).map_err(AppError::Other)?;
    {
        let conn = db.0.lock().unwrap();
        settings_set_inner(&conn, SETTING_SESSION, &cipher);
        settings_set_inner(&conn, SETTING_USER, &json!({ "username": uname, "sub": sub }).to_string());
    }
    Ok(json!({ "state": "ok", "username": uname }))
}

/// 登出：吊销 refresh_token + 清会话
#[tauri::command]
pub async fn cloud_logout(
    db: State<'_, Db>,
    key: State<'_, crypto::MasterKey>,
) -> CmdResult<()> {
    let (auth_base, refresh, client_id) = {
        let conn = db.0.lock().unwrap();
        let s = read_session(&conn, key.inner());
        match s {
            Some(s) => (s.auth_base, s.refresh, s.client_id),
            None => (String::new(), String::new(), String::new()),
        }
    };
    if !refresh.is_empty() && !auth_base.is_empty() {
        let client_id = if client_id.is_empty() { DEFAULT_CLIENT_ID } else { client_id.as_str() };
        let _ = sync_client()
            .post(format!("{auth_base}/oauth/revoke"))
            .form(&[("token", refresh.as_str()), ("client_id", client_id)])
            .send()
            .await;
    }
    let conn = db.0.lock().unwrap();
    let _ = conn.execute(
        "DELETE FROM settings WHERE key IN (?1, ?2)",
        params![SETTING_SESSION, SETTING_USER],
    );
    Ok(())
}

/* ---------- 集合同步（E 阶段闭环） ---------- */

const DEFAULT_CLIENT_ID: &str = "client_d87eba22";

/// 同步请求用的会话视图：sync_base 来自设置，其余来自加密会话
struct SyncSession {
    access: String,
    refresh: String,
    auth_base: String,
    sync_base: String,
    client_id: String,
}

fn load_session(db: &State<Db>, key: &crate::crypto::MasterKey) -> Result<SyncSession, String> {
    let conn = db.0.lock().unwrap();
    let stored = read_session(&conn, key);
    let sync_base = settings_get_inner(&conn, "cloud.sync_base")
        .unwrap_or_else(|| "https://liteinvoke.ai-as.cc".into());
    drop(conn);
    let Some(stored) = stored else {
        return Err("请先在设置中登录".into());
    };
    Ok(SyncSession {
        access: stored.access,
        refresh: stored.refresh,
        auth_base: stored.auth_base.trim_end_matches('/').to_string(),
        sync_base: sync_base.trim_end_matches('/').to_string(),
        client_id: if stored.client_id.is_empty() {
            DEFAULT_CLIENT_ID.to_string()
        } else {
            stored.client_id
        },
    })
}

/// 换到新票后回写会话（只动 access/refresh/obtained_at，其余字段原样）
fn save_tokens(db: &State<Db>, key: &crate::crypto::MasterKey, access: &str, refresh: &str) -> Result<(), String> {
    let conn = db.0.lock().unwrap();
    let mut stored = read_session(&conn, key).ok_or("会话解密失败，请重新登录")?;
    stored.access = access.to_string();
    stored.refresh = refresh.to_string();
    stored.obtained_at = now_ms();
    let plain = serde_json::to_string(&stored).map_err(|e| e.to_string())?;
    let cipher = crypto::encrypt(key, &plain).map_err(|e| e.to_string())?;
    settings_set_inner(&conn, SETTING_SESSION, &cipher);
    Ok(())
}

/// 自有服务端按 ua 分桶（版本随 CARGO_PKG_VERSION），同步请求一律带 UA
fn sync_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(format!("liteinvoke/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("reqwest client")
}

/// 401 的统一文案：把服务端拒签原因带出来（以前一律「登录已过期」，真因被吞）
fn unauthorized_msg(reason: &str) -> String {
    let r = reason.trim();
    if r.is_empty() {
        "登录已失效，请重新登录".into()
    } else if r.contains("过期") {
        format!("登录已过期（{r}），请重新登录")
    } else {
        format!("登录未被同步服务接受（{r}），请重新登录；仍失败请检查设置里的认证服务地址")
    }
}

async fn refresh_access(sess: &SyncSession) -> Result<(String, String), String> {
    let resp = sync_client()
        .post(format!("{}/oauth/token", sess.auth_base))
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", sess.refresh.as_str()),
            ("client_id", sess.client_id.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("刷新令牌请求失败：{e}"))?;
    let v: serde_json::Value = resp.json().await.map_err(|e| format!("解析失败：{e}"))?;
    let access = v
        .get("access_token")
        .and_then(|t| t.as_str())
        .ok_or_else(|| {
            format!(
                "刷新失败：{}",
                v.get("error_description").and_then(|d| d.as_str()).unwrap_or("未知错误")
            )
        })?
        .to_string();
    // 轮换型 refresh：服务端给了新的就换上，没有就沿用
    let refresh = v
        .get("refresh_token")
        .and_then(|t| t.as_str())
        .unwrap_or(&sess.refresh)
        .to_string();
    Ok((access, refresh))
}

/// 同步服务请求：401 时先用 refresh 换新票重试一次，仍 401 把服务端原因带回
async fn sync_request(
    db: &State<'_, Db>,
    key: &State<'_, crate::crypto::MasterKey>,
    method: reqwest::Method,
    url: String,
    body: Option<String>,
) -> Result<reqwest::Response, String> {
    let sess = load_session(db, key)?;
    let client = sync_client();
    let send = |token: &str| {
        let mut rb = client.request(method.clone(), &url).bearer_auth(token);
        if let Some(b) = body.as_deref() {
            rb = rb.header("Content-Type", "application/json").body(b.to_string());
        }
        rb.send()
    };
    let shorten = |t: String| t.chars().take(120).collect::<String>();
    let resp = send(&sess.access).await.map_err(|e| format!("请求失败：{e}"))?;
    if resp.status().as_u16() != 401 {
        return Ok(resp);
    }
    let reason = shorten(resp.text().await.unwrap_or_default());
    if sess.refresh.is_empty() {
        return Err(unauthorized_msg(&reason));
    }
    let (access, refresh) = refresh_access(&sess).await.map_err(|e| format!("{e}；{reason}"))?;
    save_tokens(db, key, &access, &refresh)?;
    let resp = send(&access).await.map_err(|e| format!("请求失败：{e}"))?;
    if resp.status().as_u16() == 401 {
        let r = shorten(resp.text().await.unwrap_or_default());
        return Err(unauthorized_msg(&r));
    }
    Ok(resp)
}


fn build_collection_payload(
    conn: &Connection,
    collection_id: &str,
) -> Result<serde_json::Value, String> {
    let (id, name, desc): (String, String, String) = conn
        .query_row(
            "SELECT id, name, description FROM collections WHERE id = ?1",
            params![collection_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| format!("集合不存在：{collection_id}"))?;
    let mut folders = Vec::new();
    let mut stmt = conn
        .prepare(
            "SELECT id, parent_id, name, description, sort_order FROM folders WHERE collection_id=?1 ORDER BY sort_order",
        )
        .map_err(|e| e.to_string())?;
    for row in stmt
        .query_map(params![collection_id], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "parentId": r.get::<_, Option<String>>(1)?,
                "name": r.get::<_, String>(2)?,
                "description": r.get::<_, String>(3)?,
                "sortOrder": r.get::<_, i64>(4)?,
            }))
        })
        .map_err(|e| e.to_string())?
        .flatten()
    {
        folders.push(row);
    }
    let mut requests = Vec::new();
    let mut stmt = conn
        .prepare(
            "SELECT id, folder_id, name, description, type, sort_order, config_json, credential_json, credential_source_id
             FROM requests WHERE collection_id=?1 ORDER BY sort_order, created_at",
        )
        .map_err(|e| e.to_string())?;
    for row in stmt
        .query_map(params![collection_id], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "folderId": r.get::<_, Option<String>>(1)?,
                "name": r.get::<_, String>(2)?,
                "description": r.get::<_, String>(3)?,
                "type": r.get::<_, String>(4)?,
                "sortOrder": r.get::<_, i64>(5)?,
                "config": r.get::<_, String>(6)?,
                "credentialConfig": r.get::<_, Option<String>>(7)?,
                "credentialSourceId": r.get::<_, Option<String>>(8)?,
            }))
        })
        .map_err(|e| e.to_string())?
        .flatten()
    {
        requests.push(row);
    }
    Ok(serde_json::json!({
        "kind": "liteinvoke-collection", "version": 1,
        "id": id, "name": name, "description": desc,
        "folders": folders, "requests": requests,
    }))
}

/// 上传集合到云端（整树 payload，剥运行态凭证值；token Rust 侧解密使用）
#[tauri::command]
pub async fn sync_push(
    db: State<'_, Db>,
    key: State<'_, crate::crypto::MasterKey>,
    collection_id: String,
) -> Result<serde_json::Value, String> {
    let sess = load_session(&db, &key)?;
    let payload = {
        let conn = db.0.lock().unwrap();
        build_collection_payload(&conn, &collection_id)?
    };
    let url = format!("{}/v1/collections/{collection_id}", sess.sync_base);
    let resp = sync_request(&db, &key, reqwest::Method::PUT, url, Some(payload.to_string())).await?;
    let code = resp.status().as_u16();
    if !(200..300).contains(&code) {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("上传失败（HTTP {code}）：{}", body.chars().take(200).collect::<String>()));
    }
    Ok(serde_json::json!({ "ok": true, "id": collection_id }))
}

/// 云端集合列表
#[tauri::command]
pub async fn sync_list(
    db: State<'_, Db>,
    key: State<'_, crate::crypto::MasterKey>,
) -> Result<serde_json::Value, String> {
    let sess = load_session(&db, &key)?;
    let resp = sync_request(
        &db,
        &key,
        reqwest::Method::GET,
        format!("{}/v1/collections", sess.sync_base),
        None,
    )
    .await?;
    let v: serde_json::Value = resp.json().await.map_err(|e| format!("解析失败：{e}"))?;
    Ok(v)
}

/// 云端 payload 落库（拉取）。overwrite=false 且本地已存在同 id 时返回 conflict
#[tauri::command]
pub fn sync_apply(
    db: State<Db>,
    payload: serde_json::Value,
    overwrite: bool,
) -> Result<serde_json::Value, String> {
    let id = payload
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or("payload 缺少 id")?
        .to_string();
    let collection_id = id.clone();
    let name = payload.get("name").and_then(|v| v.as_str()).unwrap_or("导入集合").to_string();
    let desc = payload.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let conn = db.0.lock().unwrap();
    let exists: i64 = conn
        .query_row("SELECT COUNT(*) FROM collections WHERE id=?1", params![id], |r| r.get(0))
        .unwrap_or(0);
    if exists > 0 && !overwrite {
        return Ok(serde_json::json!({ "conflict": true }));
    }
    if exists > 0 {
        conn.execute("DELETE FROM collections WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
    }
    let now = now_ms();
    conn.execute(
        "INSERT INTO collections (id, name, description, created_at, updated_at) VALUES (?1,?2,?3,?4,?4)",
        params![id, name, desc, now],
    )
    .map_err(|e| e.to_string())?;
    if let Some(folders) = payload.get("folders").and_then(|v| v.as_array()) {
        for f in folders {
            let fid = f.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let pid = f.get("parentId").and_then(|v| v.as_str()).map(|s| s.to_string());
            let fname = f.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let so = f.get("sortOrder").and_then(|v| v.as_i64()).unwrap_or(0);
            conn.execute(
                "INSERT INTO folders (id, collection_id, parent_id, name, description, sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, '', ?5, ?6, ?6)",
                params![fid, collection_id, pid, fname, so, now],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if let Some(requests) = payload.get("requests").and_then(|v| v.as_array()) {
        for r in requests {
            let rid = r.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let fid = r.get("folderId").and_then(|v| v.as_str()).map(|s| s.to_string());
            let rname = r.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let desc = r.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let rtype = r.get("type").and_then(|v| v.as_str()).unwrap_or("http").to_string();
            let so = r.get("sortOrder").and_then(|v| v.as_i64()).unwrap_or(0);
            let cfg = r.get("config").and_then(|v| v.as_str()).unwrap_or("{}").to_string();
            let ccfg = r.get("credentialConfig").and_then(|v| v.as_str()).map(|s| s.to_string());
            conn.execute(
                "INSERT INTO requests (id, collection_id, folder_id, name, description, type, sort_order, config_json, credential_json, credential_source_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, NULL, ?9, ?9)",
                params![rid, collection_id, fid, rname, desc, rtype, so, cfg, ccfg, now],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(serde_json::json!({ "ok": 1, "id": id }))
}

/// 拉取云端集合 payload（不落库，由 sync_apply 落库以支持冲突确认）
#[tauri::command]
pub async fn sync_fetch(
    db: State<'_, Db>,
    key: State<'_, crate::crypto::MasterKey>,
    collection_id: String,
) -> Result<serde_json::Value, String> {
    let sess = load_session(&db, &key)?;
    let resp = sync_request(
        &db,
        &key,
        reqwest::Method::GET,
        format!("{}/v1/collections/{collection_id}", sess.sync_base),
        None,
    )
    .await?;
    let code = resp.status().as_u16();
    if code == 404 {
        return Err("云端不存在该集合".into());
    }
    resp.json().await.map_err(|e| format!("解析失败：{e}"))
}

#[cfg(test)]
mod sync_error_tests {
    use super::unauthorized_msg;

    #[test]
    fn unauthorized_msg_keeps_server_reason_instead_of_generic_expired() {
        assert_eq!(unauthorized_msg(""), "登录已失效，请重新登录");
        assert!(unauthorized_msg("token 已过期，请重新登录").starts_with("登录已过期（token 已过期，请重新登录）"));
        // 真因不是过期时不能再说「已过期」——这正是 12-17 排查卡住的原因
        let m = unauthorized_msg("token 验签失败");
        assert!(m.contains("token 验签失败"), "{m}");
        assert!(!m.contains("已过期"), "{m}");
    }
}
