use crate::commands::AppError;
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// 单行 key-value（query/headers/form），enabled=false 不参与发送
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Kv {
    pub key: String,
    pub value: String,
    pub enabled: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BodySpec {
    /// none | raw | urlencoded | formdata | binary
    pub mode: String,
    pub raw: Option<String>,
    pub raw_lang: Option<String>,
    pub urlencoded: Vec<Kv>,
    pub formdata: Vec<Kv>,
    /// binary 模式：本地文件路径
    pub binary_path: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SendSpec {
    pub method: String,
    pub url: String,
    pub query: Vec<Kv>,
    pub headers: Vec<Kv>,
    pub body: BodySpec,
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    pub verify_tls: bool,
    /// system | none | custom
    pub proxy_mode: Option<String>,
    pub proxy_url: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ResponseDto {
    /// 拿到 HTTP 响应（含 4xx/5xx）
    pub ok: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    pub status: Option<u16>,
    pub status_text: Option<String>,
    pub headers: Vec<[String; 2]>,
    pub content_type: String,
    pub body_text: String,
    /// 二进制类响应（image/*）的 base64 编码；文本类为 None（body_text 即原文）
    pub body_base64: Option<String>,
    pub body_truncated: bool,
    pub body_size: u64,
    pub time_ms: u64,
    pub timing: Option<TimingDto>,
    /// 请求头 / 请求体在 HTTP/1.1 报文中的字节数（Postman Request Size 面板数据源）
    pub request_headers_size: u64,
    pub request_body_size: u64,
    /// 响应状态行 + 响应头 + 空行的字节数（Postman Response Size → Headers）
    pub response_headers_size: u64,
    pub injection: Option<crate::credential::InjectionDto>,
    pub credential_notice: Option<String>,
}

const BODY_CAP: usize = 10 * 1024 * 1024; // PRD：响应体上限 10MB 截断
const USER_AGENT: &str = concat!("LiteInvoke/", env!("CARGO_PKG_VERSION"));

/// 分阶段计时（Postman Response Time 面板数据源；毫秒，保留两位小数）
/// Option=None 表示该阶段未发生（缓存/IP 直连），前端展示为 Cache
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TimingDto {
    /// 组装请求：方法/URL 解析、客户端配置、头与请求体拼装
    pub prepare_ms: f64,
    /// 初始化连接器（代理/TLS 配置），对应 Postman 的 Socket Initialization
    pub socket_ms: Option<f64>,
    pub dns_ms: Option<f64>,
    pub tcp_ms: Option<f64>,
    /// 等待响应头到达（含 TLS 握手与服务端处理）
    pub ttfb_ms: Option<f64>,
    pub download_ms: Option<f64>,
    /// 读完后处理响应体（解码/base64），对应 Postman 的 Process
    pub process_ms: Option<f64>,
    pub total_ms: f64,
}

/// Duration → 毫秒（两位小数）：亚毫秒阶段（Socket Initialization / Process）不被取整成 0
fn dur_ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 100_000.0).round() / 100.0
}

/// 估算请求在 HTTP/1.1 报文里的头与体字节数（Postman Request Size 口径：请求行 + 头 + 空行）。
/// 入参取 `build()` 后的请求：请求级头已齐全；客户端默认头（Accept / User-Agent）与
/// hyper 发送时补的 Host / Content-Length / Transfer-Encoding 按同一规则补算。
pub(crate) fn request_size(req: &reqwest::Request, user_agent: &str) -> (u64, u64) {
    let url = req.url();
    let mut target = url.path().to_string();
    if let Some(q) = url.query() {
        target.push('?');
        target.push_str(q);
    }
    let mut n = format!("{} {} HTTP/1.1\r\n", req.method(), target).len();
    let has = |name: &str| req.headers().contains_key(name);
    for (k, v) in req.headers() {
        n += k.as_str().len() + 2 + v.len() + 2; // "Key: Value\r\n"
    }
    if !has("accept") {
        n += "Accept: */*\r\n".len();
    }
    if !has("user-agent") {
        n += "User-Agent: ".len() + user_agent.len() + 2;
    }
    if !has("host") {
        n += "Host: ".len() + host_header_value(url).len() + 2;
    }
    // 体长：内存体直接取字节；multipart 流式体以 reqwest 预写的 Content-Length 头为准
    let body_len = req
        .body()
        .and_then(|b| b.as_bytes())
        .map(|b| b.len() as u64)
        .or_else(|| {
            req.headers()
                .get(reqwest::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
        });
    match body_len {
        Some(len) => {
            if !has("content-length") {
                n += format!("Content-Length: {len}\r\n").len();
            }
        }
        None => {
            // 长度未知的流式体由 hyper 改成分块传输
            if req.body().is_some() && !has("transfer-encoding") {
                n += "Transfer-Encoding: chunked\r\n".len();
            }
        }
    }
    n += 2; // 头与体之间的空行
    (n as u64, body_len.unwrap_or(0))
}

/// hyper 写 Host 头的取值：默认端口省略，IPv6 字面量加方括号
fn host_header_value(url: &url::Url) -> String {
    let host = url.host_str().unwrap_or("");
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    match url.port() {
        Some(p) => format!("{host}:{p}"),
        None => host,
    }
}

/// 响应状态行 + 响应头 + 空行的字节数（Postman Response Size → Headers；HTTP/2 也按报文行格式估）
pub(crate) fn response_headers_size(
    version: reqwest::Version,
    status: u16,
    reason: &str,
    headers: &[[String; 2]],
) -> u64 {
    let v = match version {
        reqwest::Version::HTTP_2 => "HTTP/2",
        reqwest::Version::HTTP_3 => "HTTP/3",
        _ => "HTTP/1.1",
    };
    let mut n = format!("{v} {status} {reason}\r\n").len();
    for [k, val] in headers {
        n += k.len() + 2 + val.len() + 2;
    }
    (n + 2) as u64
}

/// 拼接 query 启用行（URL 解析失败时：无 query 行则原样放行，有则报错）
pub(crate) fn build_url(raw: &str, query: &[Kv]) -> Result<String, AppError> {
    let enabled: Vec<&Kv> = query.iter().filter(|k| k.enabled && !k.key.is_empty()).collect();
    match url::Url::parse(raw.trim()) {
        Ok(mut u) => {
            if !enabled.is_empty() {
                {
                    let mut pairs = u.query_pairs_mut();
                    for kv in enabled {
                        pairs.append_pair(&kv.key, &kv.value);
                    }
                }
            }
            Ok(u.to_string())
        }
        Err(_) => {
            if enabled.is_empty() {
                Ok(raw.trim().to_string())
            } else {
                Err(AppError::Other("URL 无效，无法拼接查询参数（检查 URL 格式或 {{变量}} 占位）".into()))
            }
        }
    }
}

fn has_header(spec: &SendSpec, name: &str) -> bool {
    spec.headers
        .iter()
        .any(|h| h.enabled && h.key.eq_ignore_ascii_case(name))
}

fn map_send_err(e: reqwest::Error) -> AppError {
    if e.is_timeout() {
        return AppError::Other("请求超时（可在请求设置中调整超时时间）".into());
    }
    if e.is_connect() {
        let msg = e.to_string();
        if msg.contains("certificate") || msg.contains("tls") || msg.contains("ssl") {
            return AppError::Other("证书校验失败（自签名证书可关闭 TLS 校验后重试）".into());
        }
        if msg.contains("dns") || msg.contains("resolve") || msg.contains("Name or service") {
            return AppError::Other("域名解析失败（DNS）：检查 URL 域名或网络".into());
        }
        return AppError::Other("连接失败：目标不可达（检查地址/端口/代理）".into());
    }
    if e.is_decode() {
        return AppError::Other("响应读取失败（解码/传输中断）".into());
    }
    if e.is_builder() {
        return AppError::Other(format!("请求构建失败：{e}"));
    }
    AppError::Other(format!("请求失败：{e}"))
}

/// SSE 等模块复用的错误文案（转为字符串）
pub fn map_send_err_pub(e: reqwest::Error) -> String {
    map_send_err(e).to_string()
}

/// 常见扩展名 → MIME（binary 模式 Content-Type；未识别不设，由服务端默认）
fn mime_by_ext(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "json" => "application/json",
        "xml" => "application/xml",
        "txt" | "log" | "csv" => "text/plain",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "bin" | "dat" => "application/octet-stream",
        _ => return None,
    })
}

/// 执行发送；返回不含耗时的响应体（耗时在外层统一测）。
/// inject_headers / inject_cookie 由凭证引擎解析后传入（手动头优先由调用方过滤）。
/// sse_channel：Some 且响应 content-type 为 text/event-stream 时，逐事件实时推流（Postman 式时间线），
/// 最终仍返回完整 DTO（body_text 为整段原文，历史/大小/耗时不变）。
pub async fn perform(
    spec: &SendSpec,
    inject_headers: &[(String, String)],
    inject_cookie: Option<&str>,
    timing: &mut TimingDto,
    sse_channel: Option<&tauri::ipc::Channel<serde_json::Value>>,
) -> Result<ResponseDto, AppError> {
    let t_prepare = std::time::Instant::now();
    let method = reqwest::Method::from_bytes(spec.method.trim().as_bytes())
        .map_err(|_| AppError::Other(format!("无效的 HTTP 方法：{}", spec.method)))?;
    let url = build_url(&spec.url, &spec.query)?;

    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_millis(if spec.timeout_ms == 0 { 30_000 } else { spec.timeout_ms }))
        .danger_accept_invalid_certs(!spec.verify_tls)
        .user_agent(USER_AGENT);
    builder = if spec.follow_redirects {
        builder.redirect(reqwest::redirect::Policy::limited(10))
    } else {
        builder.redirect(reqwest::redirect::Policy::none())
    };
    match spec.proxy_mode.as_deref().unwrap_or("system") {
        "none" => builder = builder.no_proxy(),
        "custom" => {
            let u = spec.proxy_url.as_deref().unwrap_or("").trim();
            if !u.is_empty() {
                let proxy = reqwest::Proxy::all(u)
                    .map_err(|_| AppError::Other(format!("代理地址无效：{u}")))?;
                builder = builder.proxy(proxy);
            }
        }
        _ => {} // system：reqwest 默认读取环境变量与系统代理
    }
    // 分阶段计时（Postman 七阶段）：Prepare = 组装请求，Socket Initialization = 初始化连接器，
    // DNS/TCP 先独立探测（近似首连），发送耗时扣除后即为 Waiting(TTFB 含 TLS)，最后 Process = 处理响应体
    let prepare_cfg = t_prepare.elapsed();
    let t_socket = std::time::Instant::now();
    let client = builder
        .build()
        .map_err(|e| AppError::Other(format!("客户端构建失败：{e}")))?;
    timing.socket_ms = Some(dur_ms(t_socket.elapsed()));
    let t_prepare2 = std::time::Instant::now();

    let mut rb = client.request(method, &url);
    for kv in spec.headers.iter().filter(|h| h.enabled && !h.key.is_empty()) {
        rb = rb.header(&kv.key, &kv.value);
    }
    // 凭证注入（手动同名头优先，注入只补缺）
    for (k, v) in inject_headers {
        if !has_header(spec, k) {
            rb = rb.header(k, v);
        }
    }
    if let Some(ck) = inject_cookie {
        rb = rb.header("Cookie", ck);
    }

    match spec.body.mode.as_str() {
        "raw" => {
            let text = spec.body.raw.clone().unwrap_or_default();
            if spec.body.raw_lang.as_deref() == Some("json")
                && !has_header(spec, "content-type")
                && !text.trim().is_empty()
            {
                rb = rb.header("Content-Type", "application/json");
            }
            rb = rb.body(text);
        }
        "urlencoded" => {
            let pairs: Vec<(String, String)> = spec
                .body
                .urlencoded
                .iter()
                .filter(|k| k.enabled && !k.key.is_empty())
                .map(|k| (k.key.clone(), k.value.clone()))
                .collect();
            rb = rb.form(&pairs);
        }
        "formdata" => {
            let mut form = reqwest::multipart::Form::new();
            for kv in spec.body.formdata.iter().filter(|k| k.enabled && !k.key.is_empty()) {
                form = form.text(kv.key.clone(), kv.value.clone());
            }
            rb = rb.multipart(form);
        }
        "binary" => {
            let path = spec.body.binary_path.as_deref().unwrap_or("").trim();
            if path.is_empty() {
                return Err(AppError::Other("binary 模式需要选择文件".into()));
            }
            let data = std::fs::read(path)
                .map_err(|e| AppError::Other(format!("读取文件失败（{path}）：{e}")))?;
            if let Some(mime) = mime_by_ext(path) {
                rb = rb.header("Content-Type", mime);
            }
            rb = rb.body(data);
        }
        _ => {}
    }

    timing.prepare_ms = dur_ms(prepare_cfg + t_prepare2.elapsed());

    let probe = if spec.proxy_mode.as_deref() == Some("custom")
        || std::env::var("HTTP_PROXY").is_ok()
        || std::env::var("HTTPS_PROXY").is_ok()
        || std::env::var("http_proxy").is_ok()
        || std::env::var("https_proxy").is_ok()
    {
        // 走代理时连接计时不可信，标记 Cache
        (None, None)
    } else {
        probe_connect(&url).await
    };
    timing.dns_ms = probe.0.map(dur_ms);
    timing.tcp_ms = probe.1.map(dur_ms);

    // 先 build 再 execute（与 send 等价）：拿到最终请求报文估算请求体积
    let built = rb.build().map_err(map_send_err)?;
    let (request_headers_size, request_body_size) = request_size(&built, USER_AGENT);
    let t_send = std::time::Instant::now();
    let resp = client.execute(built).await.map_err(map_send_err)?;
    let waiting = dur_ms(t_send.elapsed())
        - timing.dns_ms.unwrap_or(0.0)
        - timing.tcp_ms.unwrap_or(0.0);
    timing.ttfb_ms = Some(waiting.max(0.0));

    let status = resp.status();
    let version = resp.version();
    let headers: Vec<[String; 2]> = resp
        .headers()
        .iter()
        .map(|(k, v)| [k.as_str().to_string(), v.to_str().unwrap_or("").to_string()])
        .collect();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let reason = status.canonical_reason().unwrap_or("");
    let response_headers_size = response_headers_size(version, status.as_u16(), reason, &headers);

    let dl_start = std::time::Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    let mut truncated = false;
    let mut resp = resp;

    // SSE 响应：边读边解帧推流（前端时间线实时出），原文照常进 buf 供 Raw/历史
    let sse_ch = sse_channel.filter(|_| content_type.contains("text/event-stream"));
    if let Some(ch) = sse_ch {
        let _ = ch.send(serde_json::json!({
            "type": "open",
            "status": status.as_u16(),
            "message": format!("已连接（HTTP {}）", status.as_u16()),
        }));
    }
    let mut sse_buf: Vec<u8> = Vec::new();
    let mut sse_paused = false; // 缓冲异常后停止推流，但继续读满响应体

    while let Some(chunk) = match resp.chunk().await {
        Ok(c) => c,
        Err(e) => {
            let msg = map_send_err(e);
            if let Some(ch) = sse_ch {
                let _ = ch.send(serde_json::json!({ "type": "error", "message": msg.to_string() }));
                let _ = ch.send(serde_json::json!({ "type": "done", "reason": "read-error" }));
            }
            return Err(msg);
        }
    } {
        if let (Some(ch), false) = (sse_ch, sse_paused) {
            sse_buf.extend_from_slice(&chunk);
            for (event, id, data) in crate::sse::drain_frames(&mut sse_buf) {
                let _ = ch.send(serde_json::json!({
                    "type": "event", "event": event, "id": id, "data": data,
                    "ts": crate::sse::now_ms_u64(),
                }));
            }
            if sse_buf.len() > 1_000_000 {
                let _ = ch.send(serde_json::json!({
                    "type": "error",
                    "message": "接收缓冲异常（无空行分隔的过量数据），停止推流",
                }));
                let _ = ch.send(serde_json::json!({ "type": "done", "reason": "buffer-overflow" }));
                sse_paused = true;
            }
        }
        if buf.len() + chunk.len() > BODY_CAP {
            buf.extend_from_slice(&chunk[..BODY_CAP.saturating_sub(buf.len())]);
            truncated = true;
            break;
        }
        buf.extend_from_slice(&chunk);
    }

    if let Some(ch) = sse_ch {
        // 服务端未以空行结尾就断开：残余帧补发
        if let Some((event, id, data)) = crate::sse::final_frame(&mut sse_buf) {
            let _ = ch.send(serde_json::json!({
                "type": "event", "event": event, "id": id, "data": data,
                "ts": crate::sse::now_ms_u64(),
            }));
        }
        let _ = ch.send(serde_json::json!({
            "type": "done",
            "reason": if truncated { "size-cap" } else { "server-closed" },
        }));
    }

    timing.download_ms = Some(dur_ms(dl_start.elapsed()));

    let t_process = std::time::Instant::now();
    let body_base64 = if content_type.starts_with("image/") && !buf.is_empty() {
        Some(STANDARD.encode(&buf))
    } else {
        None
    };
    let body_text = String::from_utf8_lossy(&buf).into_owned();
    timing.process_ms = Some(dur_ms(t_process.elapsed()));
    timing.total_ms = dur_ms(t_prepare.elapsed());

    Ok(ResponseDto {
        ok: true,
        status: Some(status.as_u16()),
        status_text: Some(reason.to_string()),
        headers,
        content_type,
        body_text,
        body_base64,
        body_truncated: truncated,
        body_size: buf.len() as u64,
        timing: Some(timing.clone()),
        request_headers_size,
        request_body_size,
        response_headers_size,
        ..Default::default()
    })
}

/// 独立探测 DNS 解析与 TCP 连接耗时（近似首次连接；失败返回 None=Cache）
async fn probe_connect(url: &str) -> (Option<Duration>, Option<Duration>) {
    let Ok(u) = url::Url::parse(url) else { return (None, None) };
    let host = u.host_str().unwrap_or("").to_string();
    if host.is_empty() || host.parse::<std::net::IpAddr>().is_ok() {
        return (None, None); // IP 直连无 DNS 阶段
    }
    let port = u.port_or_known_default().unwrap_or(80);
    let dns0 = std::time::Instant::now();
    let addrs = match tokio::net::lookup_host((host.as_str(), port)).await {
        Ok(a) => a.collect::<Vec<_>>(),
        Err(_) => return (None, None),
    };
    let dns = dns0.elapsed();
    let Some(addr) = addrs.first() else {
        return (Some(dns), None);
    };
    let tcp0 = std::time::Instant::now();
    match tokio::net::TcpStream::connect(addr).await {
        Ok(_) => (Some(dns), Some(tcp0.elapsed())),
        Err(_) => (Some(dns), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::Write;

    /// SSE 响应逐事件实时推送（HTTP 打到 event-stream 端点 = Postman 时间线的数据源）：
    /// 本地起一个分批写入的 SSE 服务，断言事件按序到达、带时间戳、分批（非收完才出）。
    #[test]
    fn sse流式响应逐事件推送_带时间戳() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            // 先读完请求头再响应：不读就关闭，socket 带未读数据会发 RST（而非 FIN），
            // 客户端读到一半被重置 → 偶发「解码/传输中断」，测试变环境相关
            {
                use std::io::Read as _;
                let mut acc = Vec::new();
                let mut byte = [0u8; 1];
                loop {
                    match stream.read(&mut byte) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            acc.push(byte[0]);
                            if acc.ends_with(b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
            }
            let mut w = std::io::BufWriter::new(stream);
            let _ = w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n");
            let _ = w.flush();
            for frame in ["event: a\ndata: one\n\n", "data: 2\n\n", "event: b\ndata: 中文\n\n"] {
                std::thread::sleep(std::time::Duration::from_millis(60));
                let _ = w.write_all(frame.as_bytes());
                let _ = w.flush();
            }
            // 读完请求头后才关闭：socket 无未读数据，关闭走 FIN，客户端干净收尾
        });

        let got: std::sync::Arc<std::sync::Mutex<Vec<(String, std::time::Instant)>>> = Default::default();
        let got_in = got.clone();
        let channel = tauri::ipc::Channel::<serde_json::Value>::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(s) = body {
                got_in.lock().unwrap().push((s, std::time::Instant::now()));
            }
            Ok(())
        });

        let spec = SendSpec {
            method: "GET".into(),
            url: format!("http://127.0.0.1:{port}/"),
            timeout_ms: 5_000,
            verify_tls: true,
            follow_redirects: true,
            // 系统代理开着会把 127.0.0.1 也塞进代理（macOS 系统代理被 reqwest 默认拾取），测试必须与代理环境无关
            proxy_mode: Some("none".into()),
            ..Default::default()
        };
        let mut timing = TimingDto::default();
        let dto = tauri::async_runtime::block_on(perform(&spec, &[], None, &mut timing, Some(&channel)))
            .expect("perform 应成功");

        let msgs: Vec<(String, std::time::Instant)> = got.lock().unwrap().clone();
        let types: Vec<String> = msgs
            .iter()
            .filter_map(|(s, _)| serde_json::from_str::<serde_json::Value>(s).ok())
            .filter_map(|v| v.get("type").and_then(|t| t.as_str().map(String::from)))
            .collect();
        // open → 3 条事件 → done，顺序正确
        assert_eq!(types, ["open", "event", "event", "event", "done"]);

        // 逐条带时间戳且随流推进（分批到达，非收完才出：首末间隔 > 100ms）
        let times: Vec<std::time::Instant> = msgs.iter().map(|(_, t)| *t).collect();
        assert!(times.last().unwrap().duration_since(*times.first().unwrap()) >= std::time::Duration::from_millis(100));

        let datas: Vec<String> = msgs
            .iter()
            .filter_map(|(s, _)| serde_json::from_str::<serde_json::Value>(s).ok())
            .filter_map(|v| {
                v.get("data")
                    .and_then(|d| d.as_str().map(String::from))
            })
            .collect();
        assert_eq!(datas, ["one", "2", "中文"]);

        // 最终 DTO 完整：原文齐、时间戳在事件上
        assert!(dto.body_text.contains("data: one"));
        assert!(dto.body_text.contains("data: 中文"));
        assert!(dto.content_type.contains("text/event-stream"));
        for (s, _) in msgs.iter() {
            let v: serde_json::Value = serde_json::from_str(s).unwrap();
            if v["type"] == "event" && v.get("data").and_then(|d| d.as_str()) != Some("one") {
                assert!(v.get("ts").and_then(|t| t.as_u64()).unwrap_or(0) > 0);
            }
        }

        // Postman 面板数据源：请求/响应体积与七阶段计时齐全（GET 无体 → 请求体 0）
        assert!(dto.request_headers_size > 0);
        assert_eq!(dto.request_body_size, 0);
        assert!(dto.response_headers_size > 0);
        let t = dto.timing.expect("计时应齐全");
        assert!(t.socket_ms.is_some() && t.process_ms.is_some());
        assert!(t.ttfb_ms.unwrap() >= 0.0);
        assert!(t.total_ms >= 0.0);
    }

    /// 请求体积按 HTTP/1.1 报文口径统计：请求行 + 请求级头 + 客户端默认头（Accept / User-Agent）
    /// + hyper 补的 Host / Content-Length + 空行；用户自带的头不重复计
    #[test]
    fn 请求体积按报文口径统计_默认头由客户端补齐() {
        let url = url::Url::parse("http://api.example.com:8093/api/qa/ask/stream?q=1").unwrap();
        let mut req = reqwest::Request::new(reqwest::Method::POST, url);
        req.headers_mut()
            .insert("Content-Type", "application/json".parse().unwrap());
        *req.body_mut() = Some(reqwest::Body::from(String::from("{\"q\":1}")));
        let (headers, body) = request_size(&req, "LiteInvoke/0.3.0");
        assert_eq!(body, 7);
        let expected = "POST /api/qa/ask/stream?q=1 HTTP/1.1\r\n\
            Content-Type: application/json\r\n\
            Accept: */*\r\n\
            User-Agent: LiteInvoke/0.3.0\r\n\
            Host: api.example.com:8093\r\n\
            Content-Length: 7\r\n\
            \r\n";
        assert_eq!(headers, expected.len() as u64);

        // 自带 User-Agent：不再补默认值
        req.headers_mut().insert("User-Agent", "x".parse().unwrap());
        let (h2, _) = request_size(&req, "LiteInvoke/0.3.0");
        assert_eq!(h2, headers - "User-Agent: LiteInvoke/0.3.0".len() as u64 + "User-Agent: x".len() as u64);

        // 默认端口不写进 Host；GET 无体不出 Content-Length
        let get = reqwest::Request::new(reqwest::Method::GET, url::Url::parse("http://example.com/").unwrap());
        let (h3, b3) = request_size(&get, "LiteInvoke/0.3.0");
        assert_eq!(b3, 0);
        assert_eq!(h3, "GET / HTTP/1.1\r\nAccept: */*\r\nUser-Agent: LiteInvoke/0.3.0\r\nHost: example.com\r\n\r\n".len() as u64);
        assert_eq!(host_header_value(get.url()), "example.com");
    }

    /// 响应头体积 = 状态行 + 头 + 空行（HTTP/2 按版本串）
    #[test]
    fn 响应头体积_状态行加头加空行() {
        let headers = [["content-type".to_string(), "text/event-stream".to_string()]];
        let n = response_headers_size(reqwest::Version::HTTP_11, 200, "OK", &headers);
        assert_eq!(n, "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n".len() as u64);
        let n2 = response_headers_size(reqwest::Version::HTTP_2, 200, "OK", &headers);
        assert_eq!(n2, "HTTP/2 200 OK\r\ncontent-type: text/event-stream\r\n\r\n".len() as u64);
    }
}
