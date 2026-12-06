use crate::commands::AppError;
use prost_reflect::{DescriptorPool, DynamicMessage};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GrpcSpec {
    pub endpoint: String,
    pub tls: bool,
    pub verify_tls: bool,
    /// 自定义 CA 证书（PEM）：追加到系统信任根之后校验
    pub ca_pem: Option<String>,
    pub proto_source: String,
    pub service: String,
    pub method: String,
    pub metadata: Vec<crate::http_client::Kv>,
    pub body_json: String,
    pub timeout_ms: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GrpcResultDto {
    pub ok: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    /// 0 = 成功；其余 = gRPC 状态码
    pub grpc_status: Option<i32>,
    pub grpc_status_name: Option<String>,
    pub body_json: String,
    pub metadata: Vec<[String; 2]>,
    pub time_ms: u64,
    pub injection: Option<crate::credential::InjectionDto>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServiceInfo {
    pub name: String,
    pub methods: Vec<String>,
}

/// protox 运行时编译（写临时文件编译，自动含 well-known types）；返回编码后的 FileDescriptorSet
fn compile_proto(source: &str) -> Result<Vec<u8>, AppError> {
    use prost_reflect::prost::Message;
    let dir = std::env::temp_dir().join(format!("liteinvoke-proto-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| AppError::Other(format!("临时目录创建失败：{e}")))?;
    let file = dir.join("service.proto");
    std::fs::write(&file, source).map_err(|e| AppError::Other(format!("临时 proto 写入失败：{e}")))?;
    let fdset = protox::compile([dir.clone()], ["service.proto"])
        .map_err(|e| AppError::Other(format!("proto 编译失败（含定位信息）：\n{e}")))?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(fdset.encode_to_vec())
}

pub fn list_services(proto_source: &str) -> Result<Vec<ServiceInfo>, AppError> {
    let fdset = compile_proto(proto_source)?;
    let pool = DescriptorPool::decode(fdset.as_ref())
        .map_err(|e| AppError::Other(format!("描述符解析失败：{e}")))?;
    Ok(pool
        .services()
        .map(|s| ServiceInfo {
            name: s.full_name().to_string(),
            methods: s.methods().map(|m| m.name().to_string()).collect(),
        })
        .collect())
}

fn grpc_status_name(code: i32) -> &'static str {
    match code {
        0 => "OK",
        1 => "CANCELLED",
        2 => "UNKNOWN",
        3 => "INVALID_ARGUMENT",
        4 => "DEADLINE_EXCEEDED",
        5 => "NOT_FOUND",
        6 => "ALREADY_EXISTS",
        7 => "PERMISSION_DENIED",
        8 => "RESOURCE_EXHAUSTED",
        9 => "FAILED_PRECONDITION",
        10 => "ABORTED",
        11 => "OUT_OF_RANGE",
        12 => "UNIMPLEMENTED",
        13 => "INTERNAL",
        14 => "UNAVAILABLE",
        15 => "DATA_LOSS",
        16 => "UNAUTHENTICATED",
        _ => "UNKNOWN",
    }
}

/// 描述符感知的 gRPC codec：DynamicMessage 无 Default（需 proto 描述符初始化），
/// 因此不能用 ProstCodec，手动实现 tonic Codec（编码/解码均为 DynamicMessage）。
struct ReflectCodec {
    input: prost_reflect::MessageDescriptor,
    output: prost_reflect::MessageDescriptor,
}

impl tonic::codec::Codec for ReflectCodec {
    type Encode = DynamicMessage;
    type Decode = DynamicMessage;
    type Encoder = RefEncoder;
    type Decoder = RefDecoder;

    fn encoder(&mut self) -> Self::Encoder {
        RefEncoder { desc: self.input.clone() }
    }

    fn decoder(&mut self) -> Self::Decoder {
        RefDecoder { desc: self.output.clone() }
    }
}

struct RefEncoder {
    desc: prost_reflect::MessageDescriptor,
}

impl tonic::codec::Encoder for RefEncoder {
    type Item = DynamicMessage;
    type Error = tonic::Status;

    fn encode(
        &mut self,
        item: Self::Item,
        buf: &mut tonic::codec::EncodeBuf<'_>,
    ) -> Result<(), tonic::Status> {
        use prost_reflect::prost::Message;
        let _ = &self.desc;
        item.encode(buf).map_err(|e| {
            tonic::Status::new(tonic::Code::Internal, format!("响应编码失败：{e}"))
        })
    }
}

struct RefDecoder {
    desc: prost_reflect::MessageDescriptor,
}

impl tonic::codec::Decoder for RefDecoder {
    type Item = DynamicMessage;
    type Error = tonic::Status;

    fn decode(
        &mut self,
        buf: &mut tonic::codec::DecodeBuf<'_>,
    ) -> Result<Option<Self::Item>, tonic::Status> {
        use prost_reflect::prost::Message;
        let mut msg = DynamicMessage::new(self.desc.clone());
        msg.merge(buf).map_err(|e| {
            tonic::Status::new(
                tonic::Code::Internal,
                format!("响应解码失败（检查 proto 与服务端是否一致）：{e}"),
            )
        })?;
        Ok(Some(msg))
    }
}

fn map_connect_err(e: tonic::transport::Error) -> AppError {
    let msg = e.to_string();
    if msg.contains("refused") {
        return AppError::Other("连接失败：目标端口不可达（检查 endpoint 与服务是否在线）".into());
    }
    if msg.contains("Invalid URI") || msg.contains("endpoint") {
        return AppError::Other("endpoint 无效（格式 host:port，勿带 http:// 前缀）".into());
    }
    if msg.contains("certificate") || msg.contains("tls") {
        return AppError::Other("TLS 握手失败（明文服务请关掉 TLS；自签证书可关闭校验）".into());
    }
    AppError::Other(format!("连接失败：{msg}"))
}

pub async fn do_invoke(
    spec: &GrpcSpec,
    inject_metadata: &[(String, String)],
) -> Result<GrpcResultDto, AppError> {
    let fdset = compile_proto(&spec.proto_source)?;
    let pool = DescriptorPool::decode(fdset.as_ref())
        .map_err(|e| AppError::Other(format!("描述符解析失败：{e}")))?;
    let svc = pool
        .get_service_by_name(&spec.service)
        .ok_or_else(|| AppError::Other(format!("proto 中找不到服务：{}", spec.service)))?;
    let method = svc
        .methods()
        .find(|m| m.name() == spec.method)
        .ok_or_else(|| AppError::Other(format!("服务 {} 中找不到方法：{}", spec.service, spec.method)))?;

    // JSON → 动态消息
    let json_v: serde_json::Value = if spec.body_json.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(&spec.body_json)
            .map_err(|e| AppError::Other(format!("请求体 JSON 无效：{e}")))?
    };
    let msg = DynamicMessage::deserialize(method.input(), json_v)
        .map_err(|e| AppError::Other(format!("请求体与 proto 类型不匹配：{e}")))?;

    // 连接（h2c / TLS；MVP 不走代理）
    let scheme = if spec.tls { "https" } else { "http" };
    let endpoint_str = spec
        .endpoint
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://");
    let mut ep = tonic::transport::Endpoint::from_shared(format!("{scheme}://{endpoint_str}"))
        .map_err(|_| AppError::Other("endpoint 无效（格式 host:port）".into()))?;
    ep = ep.connect_timeout(Duration::from_secs(15));
    if spec.timeout_ms > 0 {
        ep = ep.timeout(Duration::from_millis(spec.timeout_ms));
    }
    if spec.tls {
        if !spec.verify_tls {
            return Err(AppError::Other(
                "gRPC 的「跳过 TLS 校验」暂不支持（tonic 0.13 限制）：请配置系统信任的自签 CA、或改用明文 h2c".into(),
            ));
        }
        let mut tls = tonic::transport::ClientTlsConfig::new().with_enabled_roots();
        if let Some(pem) = &spec.ca_pem {
            if !pem.trim().is_empty() {
                let cert = tonic::transport::Certificate::from_pem(pem.as_bytes());
                tls = tls.ca_certificate(cert);
            }
        }
        ep = ep
            .tls_config(tls)
            .map_err(|e| AppError::Other(format!("TLS 配置失败：{e}")))?;
    }
    let channel = ep.connect().await.map_err(map_connect_err)?;

    let mut grpc = tonic::client::Grpc::new(channel)
        .accept_compressed(tonic::codec::CompressionEncoding::Gzip)
        .send_compressed(tonic::codec::CompressionEncoding::Gzip);
    let path = http::uri::PathAndQuery::try_from(format!("/{}/{}", spec.service, spec.method))
        .map_err(|e| AppError::Other(format!("路径构造失败：{e}")))?;
    let mut req = tonic::Request::new(msg);
    // 凭证注入 metadata（手动同名优先）+ 用户手动 metadata
    for (k, v) in inject_metadata {
        if let (Ok(mk), Ok(mv)) = (
            tonic::metadata::MetadataKey::<tonic::metadata::Ascii>::from_bytes(k.as_bytes()),
            tonic::metadata::MetadataValue::try_from(v.as_str()),
        ) {
            req.metadata_mut().insert(mk, mv);
        }
    }
    for kv in spec.metadata.iter().filter(|m| m.enabled && !m.key.is_empty()) {
        if let (Ok(mk), Ok(mv)) = (
            tonic::metadata::MetadataKey::<tonic::metadata::Ascii>::from_bytes(kv.key.as_bytes()),
            tonic::metadata::MetadataValue::try_from(kv.value.as_str()),
        ) {
            req.metadata_mut().insert(mk, mv);
        }
    }
    let codec = ReflectCodec {
        input: method.input(),
        output: method.output(),
    };
    match grpc.unary(req, path, codec).await {
        Ok(resp) => {
            let metadata: Vec<[String; 2]> = resp
                .metadata()
                .iter()
                .map(|kv| metadata_kv_to_string(kv))
                .collect();
            let out = resp.into_inner();
            let body_json = serde_json::to_string_pretty(&out).unwrap_or_default();
            Ok(GrpcResultDto {
                ok: true,
                grpc_status: Some(0),
                grpc_status_name: Some("OK".into()),
                body_json,
                metadata,
                ..Default::default()
            })
        }
        Err(status) => {
            let code = status.code() as i32;
            let name = grpc_status_name(code);
            let metadata: Vec<[String; 2]> = status
                .metadata()
                .iter()
                .map(|kv| metadata_kv_to_string(kv))
                .collect();
            Ok(GrpcResultDto {
                ok: false,
                grpc_status: Some(code),
                grpc_status_name: Some(name.to_string()),
                error: Some(format!("gRPC {}: {}", name, status.message())),
                metadata,
                ..Default::default()
            })
        }
    }
}

fn metadata_kv_to_string(kv: tonic::metadata::KeyAndValueRef<'_>) -> [String; 2] {
    use tonic::metadata::KeyAndValueRef;
    match kv {
        KeyAndValueRef::Ascii(k, v) => [k.as_str().to_string(), v.to_str().unwrap_or("<binary>").to_string()],
        KeyAndValueRef::Binary(k, v) => [k.as_str().to_string(), hex_escape(&v.as_encoded_bytes())],
    }
}

fn hex_escape(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join("")
}
