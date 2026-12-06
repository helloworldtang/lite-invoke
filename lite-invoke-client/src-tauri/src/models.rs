use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CollectionDto {
    pub id: String,
    pub name: String,
    pub description: String,
    /// 集合级请求头（KvRow JSON 数组字符串；前端解析）
    pub headers_json: String,
    pub children: Vec<NodeDto>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NodeDto {
    pub id: String,
    /// "folder" | "request"
    pub kind: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub req_type: Option<String>,
    /// 该请求是凭证源（credential_json 非空）
    pub cred_source: bool,
    pub children: Vec<NodeDto>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RequestRecord {
    pub id: String,
    pub collection_id: String,
    pub folder_id: Option<String>,
    pub name: String,
    pub description: String,
    #[serde(rename = "type")]
    pub req_type: String,
    pub config_json: serde_json::Value,
    pub credential_json: Option<serde_json::Value>,
    pub credential_source_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}
