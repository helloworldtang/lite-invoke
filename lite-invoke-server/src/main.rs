// LiteInvoke 同步服务（Rust/Axum）：集合上传/拉取/列表 + 下载页
// 鉴权：AuthKeystone JWKS（RS256，kid 匹配），按 sub 隔离数据
// 部署：127.0.0.1:8400（systemd），由宿主 nginx 子域 liteinvoke.ai-as.cc 反代
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
    Router,
};
use rsa::RsaPublicKey;
use rusqlite::Connection;
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

const CLIENT_ID: &str = "client_d87eba22";
const AUTH_BASE: &str = "https://auth.ai-as.cc";
const MAX_BODY: usize = 2 << 20; // 2MB
const DATA_DIR_DEFAULT: &str = "/opt/liteinvoke/data";

struct AppState {
    db: Mutex<Connection>,
    data_dir: String,
}

type SharedState = Arc<AppState>;

/* ---------- JWKS 鉴权提取器 ---------- */

struct AuthSub(String);

#[axum::async_trait]
impl<S> axum::extract::FromRequestParts<S> for AuthSub
where
    S: Send + Sync,
{
    type Rejection = (StatusCode, String);

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        let auth = parts
            .headers
            .get("Authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let Some(token) = auth.strip_prefix("Bearer ") else {
            return Err((StatusCode::UNAUTHORIZED, "需要登录（Bearer token）".into()));
        };
        let sub = verify_sub(token).await.map_err(|e| (StatusCode::UNAUTHORIZED, e))?;
        Ok(AuthSub(sub))
    }
}

static JWKS: Mutex<Option<(HashMap<String, RsaPublicKey>, std::time::Instant)>> =
    Mutex::new(None);

async fn verify_sub(token: &str) -> Result<String, String> {
    use sha2::Digest;
    let keys = jwks_keys().await?;
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err("token 格式无效".into());
    }
    let header_json = b64url(parts[0]).ok_or("token 头无效")?;
    let hdr: serde_json::Value = serde_json::from_str(&header_json).map_err(|e| e.to_string())?;
    let kid = hdr.get("kid").and_then(|k| k.as_str()).unwrap_or("");
    let alg = hdr.get("alg").and_then(|k| k.as_str()).unwrap_or("");
    if alg != "RS256" {
        return Err("仅支持 RS256".into());
    }
    let pk = keys.get(kid).ok_or("无匹配验签密钥")?;

    use base64::Engine;
    let sig_bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(parts[2])
        .map_err(|_| "签名无效".to_string())?;
    let claims_json = b64url(parts[1]).ok_or("claims 无效")?;
    let claims: serde_json::Value =
        serde_json::from_str(&claims_json).map_err(|e| format!("claims 无效：{e}"))?;
    let sub = claims
        .get("sub")
        .and_then(|s| s.as_str())
        .ok_or("token 缺少 sub")?
        .to_string();
    let exp = claims.get("exp").and_then(|e| e.as_f64()).unwrap_or(0.0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    if exp > 0.0 && now > exp {
        return Err("token 已过期，请重新登录".into());
    }

    let mut signed = parts[0].to_owned();
    signed.push('.');
    signed.push_str(parts[1]);
    let digest = sha2::Sha256::digest(signed.as_bytes());
    use rsa::pkcs1v15::{Signature, VerifyingKey};
    use rsa::signature::Verifier;
    let vk: VerifyingKey<sha2::Sha256> = VerifyingKey::new(pk.clone());
    let sig = Signature::try_from(sig_bytes.as_slice()).map_err(|_| "签名格式无效".to_string())?;
    vk.verify(&digest, &sig).map_err(|_| "token 验签失败".to_string())?;
    Ok(sub)
}

async fn jwks_keys() -> Result<HashMap<String, RsaPublicKey>, String> {
    {
        let guard = JWKS.lock().unwrap();
        if let Some((keys, at)) = guard.as_ref() {
            if at.elapsed() < std::time::Duration::from_secs(3600) {
                return Ok(keys.clone());
            }
        }
    }
    let fresh = fetch_jwks().await?;
    {
        let mut guard = JWKS.lock().unwrap();
        if !fresh.is_empty() {
            *guard = Some((fresh.clone(), std::time::Instant::now()));
        }
    }
    Ok(fresh)
}

async fn fetch_jwks() -> Result<HashMap<String, RsaPublicKey>, String> {
    use base64::Engine;
    let resp = reqwest::get(format!("{AUTH_BASE}/.well-known/jwks.json"))
        .await
        .map_err(|e| format!("JWKS 拉取失败：{e}"))?;
    let doc: serde_json::Value = resp.json().await.map_err(|e| format!("JWKS 解析失败：{e}"))?;
    let mut out = HashMap::new();
    if let Some(keys) = doc.get("keys").and_then(|k| k.as_array()) {
        for k in keys {
            let kty = k.get("kty").and_then(|v| v.as_str()).unwrap_or("");
            let kid = k.get("kid").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let n = k.get("n").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let e = k.get("e").and_then(|v| v.as_str()).unwrap_or("AQAB").to_string();
            if kty != "RSA" || kid.is_empty() {
                continue;
            }
            let Ok(nb) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&n) else {
                continue;
            };
            let Ok(eb) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&e) else {
                continue;
            };
            let pubkey = match RsaPublicKey::new(
                rsa::BigUint::from_bytes_be(&nb),
                rsa::BigUint::from_bytes_be(&eb),
            ) {
                Ok(p) => p,
                Err(_) => continue,
            };
            out.insert(kid, pubkey);
        }
    }
    Ok(out)
}

fn b64url(s: &str) -> Option<String> {
    use base64::Engine;
    String::from_utf8(
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(s)
            .ok()?,
    )
    .ok()
}

/* ---------- main ---------- */

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn filepath_base(p: &str) -> String {
    p.rsplit(['/', '\\']).next().unwrap_or("").trim().to_string()
}

async fn landing_page() -> axum::response::Html<&'static str> {
    axum::response::Html(include_str!("../static/landing.html"))
}

/// 静态文本资源统一出口：Content-Type 必须与 <link rel="icon" type> 声明一致，
/// 否则浏览器拒收 SVG favicon；文本类带 1h 缓存。
fn static_text(mime: &'static str, body: &'static str) -> axum::response::Response {
    use axum::response::IntoResponse;
    let mut resp = ([(axum::http::header::CONTENT_TYPE, mime)], body).into_response();
    resp.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("public, max-age=3600"),
    );
    resp
}

async fn favicon() -> axum::response::Response {
    static_text("image/svg+xml", include_str!("../static/favicon.svg"))
}

async fn og_image() -> axum::response::Response {
    use axum::response::IntoResponse;
    let mut resp = (
        [(axum::http::header::CONTENT_TYPE, "image/png")],
        include_bytes!("../static/og.png").as_slice(),
    )
        .into_response();
    resp.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("public, max-age=86400"),
    );
    resp
}

async fn robots_txt() -> axum::response::Response {
    static_text("text/plain; charset=utf-8", include_str!("../static/robots.txt"))
}

async fn llms_txt() -> axum::response::Response {
    static_text("text/plain; charset=utf-8", include_str!("../static/llms.txt"))
}

async fn download_page() -> axum::response::Response {
    use axum::response::IntoResponse;
    // 页面经常改链接（发版换版本号），禁缓存保证用户立即拿到新版
    let mut resp = axum::response::Html(include_str!("../static/download.html")).into_response();
    resp.headers_mut().insert(
        "Cache-Control",
        "no-cache, must-revalidate".parse().unwrap(),
    );
    resp
}

async fn serve_dl(
    State(state): State<SharedState>,
    Path(file): Path<String>,
) -> Result<axum::response::Response, StatusCode> {
    use tokio_util::io::ReaderStream;
    let name = filepath_base(&file);
    if name.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }
    let path = format!("{}/dl/{}", state.data_dir, name);
    let meta = tokio::fs::metadata(&path).await.map_err(|_| StatusCode::NOT_FOUND)?;
    let f = tokio::fs::File::open(&path).await.map_err(|_| StatusCode::NOT_FOUND)?;
    let mime = match path.rsplit('.').next().unwrap_or("") {
        "dmg" => "application/x-apple-diskimage",
        "exe" | "msi" => "application/octet-stream",
        "gz" => "application/gzip",
        "deb" => "application/vnd.debian.binary-package",
        "txt" | "html" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    let mut hm = axum::http::HeaderMap::new();
    hm.insert("Content-Type", mime.parse().unwrap());
    hm.insert("Content-Length", meta.len().to_string().parse().unwrap());
    hm.insert(
        "Content-Disposition",
        format!("attachment; filename=\"{name}\"").parse().unwrap(),
    );
    // 流式发送：64KB 分块，不再整包读进内存（安装包 20MB × 并发下载线性放大）
    use axum::response::IntoResponse;
    Ok((hm, axum::body::Body::from_stream(ReaderStream::with_capacity(f, 64 * 1024))).into_response())
}

async fn v1_config() -> axum::Json<serde_json::Value> {
    axum::Json(json!({
        "auth_base": AUTH_BASE,
        "client_id": CLIENT_ID,
        "sync": "enabled",
        "min_app_version": "0.1.0",
    }))
}

async fn list_collections(
    State(state): State<SharedState>,
    sub: AuthSub,
) -> Result<axum::Json<serde_json::Value>, StatusCode> {
    let conn = state.db.lock().unwrap();
    let mut stmt = conn
        .prepare("SELECT id, name, updated_at FROM collections WHERE sub=? ORDER BY updated_at DESC")
        .map_err(|e| {
            eprintln!("db: {e}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    let rows = stmt
        .query_map([&sub.0], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "updatedAt": r.get::<_, i64>(2)?,
            }))
        })
        .map_err(|e| {
            eprintln!("db: {e}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    let list: Vec<_> = rows.flatten().collect();
    Ok(axum::Json(json!(list)))
}

async fn put_collection(
    State(state): State<SharedState>,
    sub: AuthSub,
    Path(id): Path<String>,
    body: axum::body::Bytes,
) -> Result<axum::Json<serde_json::Value>, StatusCode> {
    if body.len() > MAX_BODY {
        eprintln!("413: 集合包超限");
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let text = String::from_utf8_lossy(&body);
    let name = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            v.get("name")
                .and_then(|n| n.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| "未命名".into());
    let conn = state.db.lock().unwrap();
    conn.execute(
        "INSERT INTO collections (sub,id,name,payload,updated_at) VALUES (?,?,?,?,?)
         ON CONFLICT(sub,id) DO UPDATE SET payload=excluded.payload, name=excluded.name, updated_at=excluded.updated_at",
        rusqlite::params![sub.0, id, name, text.as_ref(), now_ms()],
    )
    .map_err(|e| {
        eprintln!("db: {e}");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(axum::Json(json!({ "ok": 1, "id": id })))
}

async fn get_collection(
    State(state): State<SharedState>,
    sub: AuthSub,
    Path(id): Path<String>,
) -> Result<axum::Json<serde_json::Value>, StatusCode> {
    let conn = state.db.lock().unwrap();
    let payload: String = conn
        .query_row(
            "SELECT payload FROM collections WHERE sub=? AND id=?",
            rusqlite::params![sub.0, id],
            |r| r.get(0),
        )
        .map_err(|_| StatusCode::NOT_FOUND)?;
    Ok(axum::Json(
        serde_json::from_str(&payload).unwrap_or(json!({})),
    ))
}

async fn delete_collection(
    State(state): State<SharedState>,
    sub: AuthSub,
    Path(id): Path<String>,
) -> Result<axum::Json<serde_json::Value>, StatusCode> {
    let conn = state.db.lock().unwrap();
    conn.execute(
        "DELETE FROM collections WHERE sub=? AND id=?",
        rusqlite::params![sub.0, id],
    )
    .map_err(|e| {
        eprintln!("db: {e}");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(axum::Json(json!({ "ok": 1 })))
}

#[tokio::main]
async fn main() {
    let data_dir = std::env::var("DATA_DIR").unwrap_or_else(|_| DATA_DIR_DEFAULT.to_string());
    std::fs::create_dir_all(format!("{}/dl", data_dir)).expect("创建数据目录失败");
    let db = Connection::open(format!("{}/sync.db", data_dir)).expect("打开数据库失败");
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS collections (
            sub TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL,
            payload TEXT NOT NULL, updated_at INTEGER NOT NULL,
            PRIMARY KEY (sub, id));",
    )
    .expect("建表失败");

    let state = Arc::new(AppState {
        db: Mutex::new(db),
        data_dir,
    });

    let app = Router::new()
        .route("/", get(landing_page))
        .route("/favicon.svg", get(favicon))
        .route("/og.png", get(og_image))
        .route("/robots.txt", get(robots_txt))
        .route("/llms.txt", get(llms_txt))
        .route("/download", get(download_page))
        .route("/dl/:file", get(serve_dl))
        .route("/v1/config", get(v1_config))
        .route("/v1/collections", get(list_collections))
        .route(
            "/v1/collections/:id",
            put(put_collection)
                .get(get_collection)
                .delete(delete_collection),
        )
        .with_state(state);

    let addr = std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:8400".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("绑定端口失败");
    println!("liteinvoke-sync-rs listening on {}", addr);
    axum::serve(listener, app).await.unwrap();
}
