use crate::commands::AppError;
use crate::http_client::SendSpec;
use serde_json::json;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// SSE 流式发送：连接后逐事件经 Channel 推给前端；取消/断开/出错发终态。
/// 事件协议（tag=type）：open{status} / event{event,id,data,ts} / error{message} / done{reason}
pub async fn sse_start(
    channel: tauri::ipc::Channel<serde_json::Value>,
    token: CancellationToken,
    spec: SendSpec,
) {
    let _ = channel.send(json!({ "type": "open", "status": null, "message": "连接中…" }));

    let method = match reqwest::Method::from_bytes(spec.method.trim().as_bytes()) {
        Ok(m) => m,
        Err(_) => {
            let _ = channel.send(json!({ "type": "error", "message": format!("无效的 HTTP 方法：{}", spec.method) }));
            return;
        }
    };
    let url = match crate::http_client::build_url(&spec.url, &spec.query) {
        Ok(u) => u,
        Err(e) => {
            let _ = channel.send(json!({ "type": "error", "message": e.to_string() }));
            return;
        }
    };

    // SSE 不设整体超时（PRD：不受超时限制），仅连接超时
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .danger_accept_invalid_certs(!spec.verify_tls)
        .user_agent(concat!("LiteInvoke/", env!("CARGO_PKG_VERSION")))
        .redirect(if spec.follow_redirects {
            reqwest::redirect::Policy::limited(10)
        } else {
            reqwest::redirect::Policy::none()
        });
    match spec.proxy_mode.as_deref().unwrap_or("system") {
        "none" => builder = builder.no_proxy(),
        "custom" => {
            if let Ok(p) = reqwest::Proxy::all(spec.proxy_url.as_deref().unwrap_or("").trim()) {
                builder = builder.proxy(p);
            }
        }
        _ => {}
    }
    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            let _ = channel.send(json!({ "type": "error", "message": format!("客户端构建失败：{e}") }));
            return;
        }
    };

    let mut rb = client.request(method, &url);
    for kv in spec.headers.iter().filter(|h| h.enabled && !h.key.is_empty()) {
        rb = rb.header(&kv.key, &kv.value);
    }
    if let Some(text) = &spec.body.raw {
        if spec.body.mode == "raw" && !text.is_empty() {
            if spec.body.raw_lang.as_deref() == Some("json")
                && !spec
                    .headers
                    .iter()
                    .any(|h| h.enabled && h.key.eq_ignore_ascii_case("content-type"))
            {
                rb = rb.header("Content-Type", "application/json");
            }
            rb = rb.body(text.clone());
        }
    }

    let mut resp = match rb.send().await {
        Ok(r) => r,
        Err(e) => {
            let msg = crate::http_client::map_send_err_pub(e);
            let _ = channel.send(json!({ "type": "error", "message": msg }));
            return;
        }
    };

    let _ = channel.send(json!({
        "type": "open",
        "status": resp.status().as_u16(),
        "message": format!("已连接（HTTP {}）", resp.status().as_u16()),
    }));

    // 非 2xx 且非 text/event-stream：把响应体作为 error 摘要给出
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !resp.status().is_success() && !ct.contains("text/event-stream") {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let _ = channel.send(json!({
            "type": "error",
            "message": format!("HTTP {}（非 SSE 响应）：{}", status.as_u16(), body.chars().take(300).collect::<String>()),
        }));
        let _ = channel.send(json!({ "type": "done", "reason": "non-sse-response" }));
        return;
    }

    let mut buf = String::new();
    loop {
        tokio::select! {
            c = resp.chunk() => {
                match c {
                    Ok(Some(bytes)) => buf.push_str(&String::from_utf8_lossy(&bytes)),
                    Ok(None) => break, // 服务端关闭
                    Err(e) => {
                        let _ = channel.send(json!({ "type": "error", "message": crate::http_client::map_send_err_pub(e) }));
                        let _ = channel.send(json!({ "type": "done", "reason": "read-error" }));
                        return;
                    }
                }
            }
            _ = token.cancelled() => {
                let _ = channel.send(json!({ "type": "done", "reason": "cancelled" }));
                return;
            }
        }
        // 解析完整事件（空行分隔）
        while let Some(pos) = find_frame_end(&buf) {
            let frame = buf[..pos].to_string();
            buf.drain(..pos);
            if let Some(ev) = parse_frame(&frame) {
                let _ = channel.send(json!({ "type": "event", "event": ev.0, "id": ev.1, "data": ev.2, "ts": now_ms_u64() }));
            }
        }
        if buf.len() > 1_000_000 {
            let _ = channel.send(json!({ "type": "error", "message": "接收缓冲异常（无空行分隔的过量数据），已断开" }));
            let _ = channel.send(json!({ "type": "done", "reason": "buffer-overflow" }));
            return;
        }
    }
    let _ = channel.send(json!({ "type": "done", "reason": "server-closed" }));
}

pub(crate) fn now_ms_u64() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// 事件帧以空行（\n\n / \r\n\r\n / 混合）结尾，返回含分隔符的结束位置
fn find_frame_end(buf: &str) -> Option<usize> {
    find_frame_end_bytes(buf.as_bytes())
}

/// 字节级帧定位（http_client 流式读用）：帧边界必是 ASCII \n，多字节字符不会跨帧被切
pub(crate) fn find_frame_end_bytes(buf: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i < buf.len() {
        if buf[i] == b'\n' {
            if i + 1 < buf.len() && buf[i + 1] == b'\n' {
                return Some(i + 2);
            }
            if i + 2 < buf.len() && buf[i + 1] == b'\r' && buf[i + 2] == b'\n' {
                return Some(i + 3);
            }
        }
        i += 1;
    }
    None
}

/// 从字节缓冲取出所有完整帧并解析（http_client 流式读用）；取完后缓冲只留不完整尾部。
/// 按整帧 from_utf8_lossy：帧边界对齐字节流，多字节字符不会被 chunk 边界切坏。
pub(crate) fn drain_frames(buf: &mut Vec<u8>) -> Vec<Frame> {
    let mut out = Vec::new();
    while let Some(pos) = find_frame_end_bytes(buf) {
        let frame: Vec<u8> = buf.drain(..pos).collect();
        if let Some(f) = parse_frame(&String::from_utf8_lossy(&frame)) {
            out.push(f);
        }
    }
    out
}

/// 流结束时的残余不完整帧（服务端未以空行结尾就关闭）：有内容则解析，全空白不算
pub(crate) fn final_frame(buf: &mut Vec<u8>) -> Option<Frame> {
    if buf.iter().all(|b| b.is_ascii_whitespace()) {
        buf.clear();
        return None;
    }
    let frame = String::from_utf8_lossy(buf).into_owned();
    buf.clear();
    parse_frame(&frame)
}

pub(crate) type Frame = (Option<String>, Option<String>, String);

fn parse_field_value(line: &str) -> (&str, &str) {
    match line.split_once(':') {
        Some((k, v)) => (k, v.strip_prefix(' ').unwrap_or(v)),
        None => (line, ""),
    }
}

/// SSE 帧解析：data 多行合并 \n；ignore 注释；BOM 容错
fn parse_frame(frame: &str) -> Option<Frame> {
    let mut data_lines: Vec<String> = Vec::new();
    let mut event: Option<String> = None;
    let mut id: Option<String> = None;
    for raw in frame.split('\n') {
        let line = raw.trim_end_matches('\r').trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with(':') {
            continue;
        }
        let (k, v) = parse_field_value(line);
        match k {
            "data" => data_lines.push(v.to_string()),
            "event" => event = Some(v.to_string()),
            "id" => id = Some(v.to_string()),
            _ => {}
        }
    }
    if data_lines.is_empty() && event.is_none() {
        return None;
    }
    Some((event, id, data_lines.join("\n")))
}

#[allow(dead_code)]
fn _unused(_: AppError) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 跨chunk切分也能提完整帧_含多字节字符() {
        let mut buf: Vec<u8> = Vec::new();
        // 中文字符被 chunk 边界拦腰切开
        let full = "event: delta\ndata: {\"v\":\"数据中文\"}\n\n".as_bytes();
        let (a, b) = full.split_at(full.len() - 8); // 切在"数"字中间
        buf.extend_from_slice(a);
        assert!(drain_frames(&mut buf).is_empty());
        buf.extend_from_slice(b);
        let frames = drain_frames(&mut buf);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].0.as_deref(), Some("delta"));
        assert_eq!(frames[0].2, "{\"v\":\"数据中文\"}");
        assert!(buf.is_empty());
    }

    #[test]
    fn 混合换行的帧边界() {
        let mut buf = "data: 1\r\n\r\ndata: 2\n\ndata: 3\r\n\n".as_bytes().to_vec();
        let frames = drain_frames(&mut buf);
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[2].2, "3");
        assert!(buf.is_empty());
    }

    #[test]
    fn 注释帧不产出_残余帧可取回() {
        let mut buf = ": ping\nretry: 5\ndata: x\n\nevent: tail\ndata: 末尾无空行"
            .as_bytes()
            .to_vec();
        let frames = drain_frames(&mut buf);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].2, "x");
        let tail = final_frame(&mut buf);
        assert_eq!(tail.unwrap().2, "末尾无空行");
        // 全空白的残余不算帧
        let mut empty = b"\r\n  \n".to_vec();
        assert!(final_frame(&mut empty).is_none());
        assert!(empty.is_empty());
    }
}
