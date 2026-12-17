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
/// 自动更新清单（make-update-json.sh 每版重传），首页 CTA 的版本与安装包链接取自这里
const UPDATE_MANIFEST: &str =
    "https://liteinvoke-download-1255579731.cos.ap-shanghai.myqcloud.com/update.json";

struct AppState {
    db: Mutex<Connection>,
    data_dir: String,
    update_manifest: String,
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
        let ua = parts
            .headers
            .get("User-Agent")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("-")
            .to_string();
        let auth = parts
            .headers
            .get("Authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let Some(token) = auth.strip_prefix("Bearer ") else {
            eprintln!("auth 401 need-bearer path={} ua={ua}", parts.uri.path());
            return Err((StatusCode::UNAUTHORIZED, "需要登录（Bearer token）".into()));
        };
        // 拒签原因进日志：客户端把所有 401 都显示成「登录已过期」，不记日志就查不到真因
        let sub = verify_sub(token).await.map_err(|e| {
            let (kid, alg) = jwt_header(token);
            eprintln!("auth 401 {e} path={} kid={kid} alg={alg} ua={ua}", parts.uri.path());
            (StatusCode::UNAUTHORIZED, e)
        })?;
        Ok(AuthSub(sub))
    }
}

static JWKS: Mutex<Option<(HashMap<String, RsaPublicKey>, std::time::Instant)>> =
    Mutex::new(None);

async fn verify_sub(token: &str) -> Result<String, String> {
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
    verify_rs256(pk, signed.as_bytes(), &sig_bytes).map_err(|_| "token 验签失败".to_string())?;
    Ok(sub)
}

/// RS256 = RSASSA-PKCS1-v1_5 over SHA-256(header.payload)。
/// 注意 rsa 0.9 的 `Verifier::verify(msg, sig)` 会**自己对 msg 再 hash 一次**——
/// 以前这里传的是已算好的摘要，等于双重哈希，任何 token 都验不过（12-17 根因）。传原文。
fn verify_rs256(pk: &RsaPublicKey, signing_input: &[u8], sig_bytes: &[u8]) -> Result<(), String> {
    use rsa::pkcs1v15::{Signature, VerifyingKey};
    use rsa::signature::Verifier;
    let vk: VerifyingKey<sha2::Sha256> = VerifyingKey::new(pk.clone());
    let sig = Signature::try_from(sig_bytes).map_err(|_| "签名格式无效".to_string())?;
    vk.verify(signing_input, &sig).map_err(|e| e.to_string())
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

/// 只解码 JWT 头取 kid / alg（不验签），给 401 日志用；解不出就回 `-`
fn jwt_header(token: &str) -> (String, String) {
    let Some(h) = token.split('.').next().and_then(b64url) else {
        return ("-".into(), "-".into());
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&h) else {
        return ("-".into(), "-".into());
    };
    let g = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("-").to_string();
    (g("kid"), g("alg"))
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

/// 安装包文件名白名单：仅 ASCII 字母数字与 `._-`，且不以 `.` 开头。
/// 文件名会拼进本地路径与 Content-Disposition，白名单一并挡掉控制字符、隐藏文件与目录名。
fn is_safe_dl_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn dl_mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "dmg" => "application/x-apple-diskimage",
        // exe/msi 保持 octet-stream：企业网关对 x-msdownload 更敏感
        "exe" | "msi" => "application/octet-stream",
        "gz" => "application/gzip",
        "deb" => "application/vnd.debian.binary-package",
        "txt" | "html" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// 安装包直出。tower-http ServeFile 原生处理 Range/If-Range：浏览器下载中断后点「继续」
/// 带 Range 重连拿到 206 续传，越界给 416。此前整包 200 直出，中断只能从零重来。
/// 文件名由 Content-Disposition 给定（对象存储裸 attachment 曾让浏览器编 UUID 名）。
async fn serve_dl(
    State(state): State<SharedState>,
    Path(file): Path<String>,
    req: axum::extract::Request,
) -> axum::response::Response {
    use axum::http::header::{ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_TYPE};
    use axum::http::HeaderValue;
    use axum::response::IntoResponse;
    use tower::ServiceExt;
    use tower_http::services::ServeFile;

    let name = filepath_base(&file);
    let not_found = || StatusCode::NOT_FOUND.into_response();
    if !is_safe_dl_name(&name) {
        return not_found();
    }
    let path = format!("{}/dl/{}", state.data_dir, name);
    // ServeFile 的 Error = Infallible：文件不存在/不可读以 404 响应返回，不走 Result::Err
    let mut resp = ServeFile::new(path)
        .oneshot(req)
        .await
        .expect("ServeFile 错误类型为 Infallible")
        .map(axum::body::Body::new);
    if resp.status() == StatusCode::NOT_FOUND {
        return not_found();
    }
    let headers = resp.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(dl_mime(&name)));
    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(
        CONTENT_DISPOSITION,
        format!("attachment; filename=\"{name}\"")
            .parse()
            .expect("白名单文件名必可作 header 值"),
    );
    resp
}

async fn v1_config() -> axum::Json<serde_json::Value> {
    axum::Json(json!({
        "auth_base": AUTH_BASE,
        "client_id": CLIENT_ID,
        "sync": "enabled",
        "min_app_version": "0.1.0",
    }))
}

/* ---------- 最新版本清单（首页 CTA 用） ---------- */

/// 按清单地址缓存的最新版本，10 分钟刷新一次
static LATEST: Mutex<Option<HashMap<String, (serde_json::Value, std::time::Instant)>>> =
    Mutex::new(None);

const LATEST_TTL: std::time::Duration = std::time::Duration::from_secs(600);

/// COS 桶未开 CORS，页面拿不到 update.json；这里做同源只读代理。
/// 首页按访问者系统选安装包，版本与链接都从这里取——发版后不用再手改首页。
async fn v1_latest(
    State(state): State<SharedState>,
) -> Result<axum::Json<serde_json::Value>, StatusCode> {
    let cached = LATEST.lock().unwrap().clone();
    if let Some(cache) = cached {
        if let Some((v, at)) = cache.get(&state.update_manifest) {
            if at.elapsed() < LATEST_TTL {
                return Ok(axum::Json(v.clone()));
            }
        }
    }
    let v = fetch_latest(&state.update_manifest).await.map_err(|e| {
        eprintln!("latest: {e}");
        StatusCode::BAD_GATEWAY
    })?;
    LATEST
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(
            state.update_manifest.clone(),
            (v.clone(), std::time::Instant::now()),
        );
    Ok(axum::Json(v))
}

/// 只透出页面要用的字段：版本、发布时间、各平台下载地址（签名不上页面）
async fn fetch_latest(manifest: &str) -> Result<serde_json::Value, String> {
    let resp = reqwest::get(manifest)
        .await
        .map_err(|e| format!("拉取 update.json 失败：{e}"))?;
    let doc: serde_json::Value = resp.json().await.map_err(|e| format!("解析失败：{e}"))?;
    let mut platforms = serde_json::Map::new();
    if let Some(p) = doc.get("platforms").and_then(|p| p.as_object()) {
        for (key, entry) in p {
            if let Some(url) = entry.get("url").and_then(|u| u.as_str()) {
                platforms.insert(key.clone(), json!(url));
            }
        }
    }
    Ok(json!({
        "version": doc.get("version").cloned().unwrap_or(serde_json::Value::Null),
        "pub_date": doc.get("pub_date").cloned().unwrap_or(serde_json::Value::Null),
        "platforms": platforms,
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

fn open_db(path: &str) -> Connection {
    let db = Connection::open(path).expect("打开数据库失败");
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS collections (
            sub TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL,
            payload TEXT NOT NULL, updated_at INTEGER NOT NULL,
            PRIMARY KEY (sub, id));",
    )
    .expect("建表失败");
    db
}

fn build_router(state: SharedState) -> Router {
    Router::new()
        .route("/", get(landing_page))
        .route("/favicon.svg", get(favicon))
        .route("/og.png", get(og_image))
        .route("/robots.txt", get(robots_txt))
        .route("/llms.txt", get(llms_txt))
        .route("/download", get(download_page))
        .route("/dl/:file", get(serve_dl))
        .route("/v1/config", get(v1_config))
        .route("/v1/latest", get(v1_latest))
        .route("/v1/collections", get(list_collections))
        .route(
            "/v1/collections/:id",
            put(put_collection)
                .get(get_collection)
                .delete(delete_collection),
        )
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let data_dir = std::env::var("DATA_DIR").unwrap_or_else(|_| DATA_DIR_DEFAULT.to_string());
    std::fs::create_dir_all(format!("{}/dl", data_dir)).expect("创建数据目录失败");
    let db = open_db(&format!("{}/sync.db", data_dir));

    let state = Arc::new(AppState {
        db: Mutex::new(db),
        data_dir,
        update_manifest: UPDATE_MANIFEST.to_string(),
    });

    let app = build_router(state);

    let addr = std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:8400".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("绑定端口失败");
    println!("liteinvoke-sync-rs listening on {}", addr);
    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use rsa::pkcs1v15::SigningKey;
    use rsa::signature::{SignatureEncoding, Signer};

    /// 用本地密钥真签一个 RS256 JWT，走 verify_rs256：此前把摘要当原文传给 verify()（双重哈希），
    /// 任何真 token 都验不过——这条测试就是为它立的。
    #[test]
    fn verify_rs256_accepts_a_real_token_and_rejects_tampering() {
        let mut rng = rand::thread_rng();
        let sk = rsa::RsaPrivateKey::new(&mut rng, 2048).unwrap();
        let pk = rsa::RsaPublicKey::from(&sk);
        let b64 = |b: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
        let header = b64(br#"{"alg":"RS256","typ":"JWT","kid":"test"}"#);
        let claims = b64(br#"{"sub":"u1","exp":9999999999}"#);
        let signing_input = format!("{header}.{claims}");
        let signer: SigningKey<sha2::Sha256> = SigningKey::new(sk);
        let sig = signer.sign(signing_input.as_bytes());
        let sig_bytes = sig.to_vec();
        assert!(verify_rs256(&pk, signing_input.as_bytes(), &sig_bytes).is_ok(), "真 token 必须验过");

        let tampered = format!("{header}.{}", b64(br#"{"sub":"u2","exp":9999999999}"#));
        assert!(verify_rs256(&pk, tampered.as_bytes(), &sig_bytes).is_err(), "改了 claims 必须拒绝");
        let mut bad = sig_bytes.clone();
        bad[0] ^= 0xff;
        assert!(verify_rs256(&pk, signing_input.as_bytes(), &bad).is_err(), "改了签名必须拒绝");
    }
    use axum::body::Body;
    use axum::http::{header, Request};
    use axum::response::Response;
    use std::path::{Path, PathBuf};
    use tower::ServiceExt;

    const PKG: &str = "LiteInvoke_0.0.0_x64-setup.exe";

    /// 临时数据目录 + 1024 字节确定性测试包（0..=255 循环四轮）
    fn temp_dl_dir(tag: &str) -> (PathBuf, Vec<u8>) {
        let dir =
            std::env::temp_dir().join(format!("liteinvoke-dl-test-{}-{tag}", std::process::id()));
        let dl = dir.join("dl");
        std::fs::create_dir_all(&dl).unwrap();
        let body: Vec<u8> = (0..=255u8).cycle().take(1024).collect();
        std::fs::write(dl.join(PKG), &body).unwrap();
        std::fs::write(dl.join(".hidden"), b"secret").unwrap();
        (dir, body)
    }

    fn app(dir: &Path) -> Router {
        let conn = open_db(&dir.join("sync.db").to_string_lossy());
        build_router(Arc::new(AppState {
            db: Mutex::new(conn),
            data_dir: dir.to_string_lossy().into_owned(),
            update_manifest: String::new(),
        }))
    }

    /// 本地假清单服务，替代 COS：验证 /v1/latest 的代理与字段裁剪
    async fn fake_manifest_server(body: &'static str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let doc = serde_json::from_str::<serde_json::Value>(body).unwrap();
        let router = Router::new().route(
            "/update.json",
            // 测试模块里的 get 助手遮蔽了 axum::routing::get，这里写全路径
            axum::routing::get(move || {
                let doc = doc.clone();
                async move { axum::response::Json(doc) }
            }),
        );
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{addr}/update.json")
    }

    fn latest_state(manifest: String) -> SharedState {
        Arc::new(AppState {
            db: Mutex::new(open_db(":memory:")),
            data_dir: String::new(),
            update_manifest: manifest,
        })
    }

    #[tokio::test]
    async fn latest_proxies_version_and_urls_without_signatures() {
        let manifest = fake_manifest_server(
            r#"{"version":"9.9.9","pub_date":"2026-12-17T00:00:00Z","notes":"x","platforms":{
                "windows-x86_64-nsis":{"signature":"SIG","url":"https://cos/LiteInvoke_9.9.9_x64-setup.exe"},
                "darwin-aarch64":{"signature":"SIG","url":"https://cos/LiteInvoke_aarch64.app.tar.gz"}}}"#,
        )
        .await;
        let resp = v1_latest(State(latest_state(manifest))).await.unwrap();
        let v = serde_json::to_value(resp.0).unwrap();
        assert_eq!(v["version"], "9.9.9");
        assert_eq!(v["pub_date"], "2026-12-17T00:00:00Z");
        assert_eq!(
            v["platforms"]["windows-x86_64-nsis"],
            "https://cos/LiteInvoke_9.9.9_x64-setup.exe"
        );
        assert!(v.to_string().find("signature").is_none(), "签名不该上页面");
        assert!(v.get("notes").is_none());
    }

    #[tokio::test]
    async fn latest_unreachable_is_bad_gateway() {
        // 端口 1 几乎必拒绝连接：清单拿不到时给 502，页面回退到下载页
        let err = v1_latest(State(latest_state("http://127.0.0.1:1/update.json".into())))
            .await
            .unwrap_err();
        assert_eq!(err, StatusCode::BAD_GATEWAY);
    }

    async fn get(app: Router, uri: &str, range: Option<&str>) -> Response {
        let mut b = Request::builder().uri(uri);
        if let Some(r) = range {
            b = b.header(header::RANGE, r);
        }
        app.oneshot(b.body(Body::empty()).unwrap()).await.unwrap()
    }

    async fn body_bytes(resp: Response) -> Vec<u8> {
        axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec()
    }

    #[tokio::test]
    async fn full_download_advertises_ranges_and_filename() {
        let (dir, body) = temp_dl_dir("full");
        let resp = get(app(&dir), &format!("/dl/{PKG}"), None).await;
        assert_eq!(resp.status(), StatusCode::OK);
        let h = resp.headers();
        assert_eq!(h[header::CONTENT_TYPE], "application/octet-stream");
        assert_eq!(
            h[header::CONTENT_DISPOSITION],
            format!("attachment; filename=\"{PKG}\"")
        );
        assert_eq!(h[header::ACCEPT_RANGES], "bytes");
        assert_eq!(h[header::CONTENT_LENGTH], "1024");
        assert_eq!(body_bytes(resp).await, body);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn range_request_resumes_from_offset() {
        let (dir, body) = temp_dl_dir("resume");
        // 浏览器「继续」：从第 600 字节续传到末尾
        let resp = get(app(&dir), &format!("/dl/{PKG}"), Some("bytes=600-")).await;
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(resp.headers()[header::CONTENT_RANGE], "bytes 600-1023/1024");
        assert_eq!(resp.headers()[header::CONTENT_LENGTH], "424");
        assert_eq!(body_bytes(resp).await, body[600..]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn bounded_and_unsatisfiable_ranges() {
        let (dir, body) = temp_dl_dir("bounded");
        let app = app(&dir);
        let resp = get(app.clone(), &format!("/dl/{PKG}"), Some("bytes=100-199")).await;
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(body_bytes(resp).await, body[100..200]);

        let resp = get(app, &format!("/dl/{PKG}"), Some("bytes=5000-6000")).await;
        assert_eq!(resp.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(resp.headers()[header::CONTENT_RANGE], "bytes */1024");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn missing_hidden_and_traversal_names_are_404() {
        let (dir, _body) = temp_dl_dir("missing");
        let app = app(&dir);
        for uri in [
            "/dl/nope.exe",
            "/dl/.hidden",
            "/dl/..%2Fsync.db",
            "/dl/sync.db",
        ] {
            let resp = get(app.clone(), uri, None).await;
            assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{uri}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
