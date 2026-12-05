use crate::http_client::SendSpec;

/// bash 单引号转义：' → '\''
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// 复制为 curl：与实际发送同语义（URL 拼接、启用行、body 模式与自动 Content-Type）
pub fn build_curl(spec: &SendSpec) -> Result<String, String> {
    let url = crate::http_client::build_url(&spec.url, &spec.query)
        .map_err(|e| e.to_string())?;

    let mut parts: Vec<String> = vec!["curl".into()];
    let method = spec.method.trim().to_uppercase();
    if method != "GET" {
        parts.push("-X".into());
        parts.push(shell_quote(&method));
    }
    parts.push(shell_quote(&url));

    // Content-Type：body 模式自动补的也要如实出现在 curl 里
    let user_ct = spec
        .headers
        .iter()
        .any(|h| h.enabled && h.key.eq_ignore_ascii_case("content-type"));
    let mut auto_ct: Option<&'static str> = None;
    match spec.body.mode.as_str() {
        "raw" => {
            if spec.body.raw_lang.as_deref() == Some("json")
                && !user_ct
                && !spec.body.raw.as_deref().unwrap_or("").trim().is_empty()
            {
                auto_ct = Some("application/json");
            }
        }
        "urlencoded" => auto_ct = Some("application/x-www-form-urlencoded"),
        "formdata" => auto_ct = None, // multipart 由 -F 隐含，curl 自带 boundary
        _ => {}
    }
    if let Some(ct) = auto_ct {
        parts.push("-H".into());
        parts.push(shell_quote(&format!("Content-Type: {ct}")));
    }

    for h in spec.headers.iter().filter(|h| h.enabled && !h.key.is_empty()) {
        parts.push("-H".into());
        parts.push(shell_quote(&format!("{}: {}", h.key, h.value)));
    }

    match spec.body.mode.as_str() {
        "raw" => {
            let text = spec.body.raw.clone().unwrap_or_default();
            if !text.is_empty() {
                parts.push("--data-raw".into());
                parts.push(shell_quote(&text));
            }
        }
        "urlencoded" => {
            for kv in spec.body.urlencoded.iter().filter(|k| k.enabled && !k.key.is_empty()) {
                parts.push("--data-urlencode".into());
                parts.push(shell_quote(&format!("{}={}", kv.key, kv.value)));
            }
        }
        "formdata" => {
            for kv in spec.body.formdata.iter().filter(|k| k.enabled && !k.key.is_empty()) {
                parts.push("-F".into());
                parts.push(shell_quote(&format!("{}={}", kv.key, kv.value)));
            }
        }
        "binary" => {
            let path = spec.body.binary_path.as_deref().unwrap_or("").trim();
            if !path.is_empty() {
                parts.push("--data-binary".into());
                parts.push(shell_quote(&format!("@{path}")));
            }
        }
        _ => {}
    }

    // 可选行为旗标（与发送语义一致）
    if !spec.follow_redirects {
        // curl 默认不跟随，无需旗标
    }
    if !spec.verify_tls {
        parts.push("-k".into());
    }

    Ok(parts.join(" "))
}
