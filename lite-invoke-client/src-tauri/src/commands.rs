use crate::db::Db;
use crate::http_client::{perform, ResponseDto, SendSpec};
use crate::import_postman::ImportResult;
use crate::models::{CollectionDto, NodeDto, RequestRecord};
use crate::state::Cancels;
use crate::util::{next_id, now_ms};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::sync::MutexGuard;
use tauri::{AppHandle, State};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("数据库错误：{0}")]
    Db(#[from] rusqlite::Error),
    #[error("{0}")]
    Other(String),
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type CmdResult<T> = Result<T, AppError>;

fn non_empty(name: &str) -> CmdResult<String> {
    let t = name.trim().to_string();
    if t.is_empty() {
        Err(AppError::Other("名称不能为空".into()))
    } else {
        Ok(t)
    }
}

fn conn<'a>(db: &'a State<Db>) -> MutexGuard<'a, Connection> {
    db.0.lock().unwrap()
}

const REQUEST_COLS: &str =
    "id, collection_id, folder_id, name, description, type, config_json, credential_json, credential_source_id, created_at, updated_at";

fn row_to_request(r: &rusqlite::Row) -> rusqlite::Result<RequestRecord> {
    let config_json: String = r.get(6)?;
    let credential_json: Option<String> = r.get(7)?;
    Ok(RequestRecord {
        id: r.get(0)?,
        collection_id: r.get(1)?,
        folder_id: r.get(2)?,
        name: r.get(3)?,
        description: r.get(4)?,
        req_type: r.get(5)?,
        config_json: serde_json::from_str(&config_json).unwrap_or(serde_json::Value::Null),
        credential_json: credential_json.and_then(|s| serde_json::from_str(&s).ok()),
        credential_source_id: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

fn get_request_row(conn: &Connection, id: &str) -> CmdResult<RequestRecord> {
    conn.query_row(
        &format!("SELECT {REQUEST_COLS} FROM requests WHERE id = ?1"),
        params![id],
        row_to_request,
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => AppError::Other("请求不存在".into()),
        other => other.into(),
    })
}

// ---------- 树加载 ----------

struct FolderRow {
    id: String,
    name: String,
    sort_order: i64,
    created_at: i64,
}

fn folders_of(
    conn: &Connection,
    collection_id: &str,
    parent_id: Option<&str>,
) -> CmdResult<Vec<FolderRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, sort_order, created_at FROM folders
         WHERE collection_id = ?1 AND parent_id IS ?2
         ORDER BY sort_order, created_at",
    )?;
    let rows = stmt
        .query_map(params![collection_id, parent_id], |r| {
            Ok(FolderRow {
                id: r.get(0)?,
                name: r.get(1)?,
                sort_order: r.get(2)?,
                created_at: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

struct RequestRow {
    id: String,
    name: String,
    req_type: String,
    sort_order: i64,
    created_at: i64,
    cred_source: bool,
}

fn requests_of(
    conn: &Connection,
    collection_id: &str,
    folder_id: Option<&str>,
) -> CmdResult<Vec<RequestRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, type, sort_order, created_at, credential_json IS NOT NULL FROM requests
         WHERE collection_id = ?1 AND folder_id IS ?2
         ORDER BY sort_order, created_at",
    )?;
    let rows = stmt
        .query_map(params![collection_id, folder_id], |r| {
            Ok(RequestRow {
                id: r.get(0)?,
                name: r.get(1)?,
                req_type: r.get(2)?,
                sort_order: r.get(3)?,
                created_at: r.get(4)?,
                cred_source: r.get::<_, Option<bool>>(5)?.unwrap_or(false),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 递归组装某父节点（集合根或某文件夹）下的 children，按 sort_order 交错排列文件夹与请求
fn build_children(
    conn: &Connection,
    collection_id: &str,
    folder_id: Option<&str>,
) -> CmdResult<Vec<NodeDto>> {
    let mut items: Vec<(i64, i64, NodeDto)> = Vec::new();
    for f in folders_of(conn, collection_id, folder_id)? {
        let children = build_children(conn, collection_id, Some(&f.id))?;
        items.push((
            f.sort_order,
            f.created_at,
            NodeDto {
                id: f.id,
                kind: "folder".into(),
                name: f.name,
                req_type: None,
                cred_source: false,
                children,
            },
        ));
    }
    for q in requests_of(conn, collection_id, folder_id)? {
        items.push((
            q.sort_order,
            q.created_at,
            NodeDto {
                id: q.id,
                kind: "request".into(),
                name: q.name,
                req_type: Some(q.req_type),
                cred_source: q.cred_source,
                children: Vec::new(),
            },
        ));
    }
    items.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    Ok(items.into_iter().map(|(_, _, n)| n).collect())
}

#[tauri::command]
pub fn load_tree(db: State<Db>) -> CmdResult<Vec<CollectionDto>> {
    let conn = conn(&db);
    let mut stmt = conn.prepare(
        "SELECT id, name, description, headers_json FROM collections ORDER BY name COLLATE NOCASE, created_at",
    )?;
    let cols = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut out = Vec::with_capacity(cols.len());
    for (id, name, description, headers_json) in cols {
        let children = build_children(&conn, &id, None)?;
        out.push(CollectionDto {
            id,
            name,
            description,
            headers_json,
            children,
        });
    }
    Ok(out)
}

// ---------- 集合 ----------

#[tauri::command]
pub fn create_collection(db: State<Db>, name: String) -> CmdResult<String> {
    let name = non_empty(&name)?;
    let conn = conn(&db);
    let id = next_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO collections (id, name, description, created_at, updated_at) VALUES (?1, ?2, '', ?3, ?3)",
        params![id, name, now],
    )?;
    Ok(id)
}

/// 保存集合级请求头（headersJson 为 KvRow JSON 数组字符串）
#[tauri::command]
pub fn save_collection_headers(
    db: State<Db>,
    id: String,
    headers_json: String,
) -> CmdResult<()> {
    let conn = conn(&db);
    // 宽松校验：必须是 JSON 数组
    let parsed: serde_json::Value =
        serde_json::from_str(&headers_json).map_err(|e| AppError::Other(format!("headersJson 不是合法 JSON：{e}")))?;
    if !parsed.is_array() {
        return Err(AppError::Other("headersJson 必须是数组".into()));
    }
    conn.execute(
        "UPDATE collections SET headers_json = ?1, updated_at = ?2 WHERE id = ?3",
        params![headers_json, now_ms(), id],
    )?;
    Ok(())
}

#[tauri::command]
pub fn rename_collection(db: State<Db>, id: String, name: String) -> CmdResult<()> {
    let name = non_empty(&name)?;
    let conn = conn(&db);
    let n = conn.execute(
        "UPDATE collections SET name = ?1, updated_at = ?2 WHERE id = ?3",
        params![name, now_ms(), id],
    )?;
    if n == 0 {
        return Err(AppError::Other("集合不存在".into()));
    }
    Ok(())
}

#[tauri::command]
pub fn delete_collection(db: State<Db>, id: String) -> CmdResult<()> {
    let conn = conn(&db);
    conn.execute("DELETE FROM collections WHERE id = ?1", params![id])?;
    Ok(())
}

// ---------- 文件夹 ----------

#[tauri::command]
pub fn create_folder(
    db: State<Db>,
    collection_id: String,
    parent_id: Option<String>,
    name: String,
) -> CmdResult<String> {
    let name = non_empty(&name)?;
    let conn = conn(&db);
    let id = next_id();
    let now = now_ms();
    let sort_order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM folders WHERE collection_id = ?1 AND parent_id IS ?2",
        params![collection_id, parent_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO folders (id, collection_id, parent_id, name, description, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, '', ?5, ?6, ?6)",
        params![id, collection_id, parent_id, name, sort_order, now],
    )?;
    Ok(id)
}

#[tauri::command]
pub fn rename_folder(db: State<Db>, id: String, name: String) -> CmdResult<()> {
    let name = non_empty(&name)?;
    let conn = conn(&db);
    let n = conn.execute(
        "UPDATE folders SET name = ?1, updated_at = ?2 WHERE id = ?3",
        params![name, now_ms(), id],
    )?;
    if n == 0 {
        return Err(AppError::Other("文件夹不存在".into()));
    }
    Ok(())
}

#[tauri::command]
pub fn delete_folder(db: State<Db>, id: String) -> CmdResult<()> {
    let conn = conn(&db);
    conn.execute("DELETE FROM folders WHERE id = ?1", params![id])?;
    Ok(())
}

// ---------- 请求 ----------

#[tauri::command]
pub fn create_request(
    db: State<Db>,
    collection_id: String,
    folder_id: Option<String>,
    req_type: String,
    name: String,
    config_json: serde_json::Value,
    credential_source_id: Option<String>,
    credential_json: Option<serde_json::Value>,
) -> CmdResult<String> {
    if !matches!(req_type.as_str(), "http" | "sse" | "grpc") {
        return Err(AppError::Other(format!("不支持的请求类型：{req_type}")));
    }
    let name = non_empty(&name)?;
    let conn = conn(&db);
    let id = next_id();
    let now = now_ms();
    let sort_order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM requests WHERE collection_id = ?1 AND folder_id IS ?2",
        params![collection_id, folder_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO requests (id, collection_id, folder_id, name, description, type, sort_order, config_json, credential_json, credential_source_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, '', ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            id,
            collection_id,
            folder_id,
            name,
            req_type,
            sort_order,
            config_json.to_string(),
            credential_json.map(|v| v.to_string()),
            credential_source_id,
            now
        ],
    )?;
    Ok(id)
}

/// 复制请求：同文件夹尾部追加「xx 副本」，配置与凭证规则一并拷贝
#[tauri::command]
pub fn duplicate_request(db: State<Db>, id: String) -> CmdResult<String> {
    let conn = conn(&db);
    let src = get_request_row(&conn, &id)?;
    let new_id = next_id();
    let now = now_ms();
    let sort_order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM requests WHERE collection_id = ?1 AND folder_id IS ?2",
        params![src.collection_id, src.folder_id],
        |r| r.get(0),
    )?;
    let credential_json = src
        .credential_json
        .as_ref()
        .map(|v| v.to_string())
        .unwrap_or_default();
    conn.execute(
        "INSERT INTO requests (id, collection_id, folder_id, name, description, type, sort_order, config_json, credential_json, credential_source_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![
            new_id,
            src.collection_id,
            src.folder_id,
            format!("{} 副本", src.name),
            src.description,
            src.req_type,
            sort_order,
            serde_json::to_string(&src.config_json)
                .unwrap_or_else(|_| "{}".into()),
            if credential_json.is_empty() { None } else { Some(credential_json) },
            src.credential_source_id,
            now
        ],
    )?;
    Ok(new_id)
}

#[tauri::command]
pub fn rename_request(db: State<Db>, id: String, name: String) -> CmdResult<()> {
    let name = non_empty(&name)?;
    let conn = conn(&db);
    let n = conn.execute(
        "UPDATE requests SET name = ?1, updated_at = ?2 WHERE id = ?3",
        params![name, now_ms(), id],
    )?;
    if n == 0 {
        return Err(AppError::Other("请求不存在".into()));
    }
    Ok(())
}

#[tauri::command]
pub fn get_request(db: State<Db>, id: String) -> CmdResult<RequestRecord> {
    let conn = conn(&db);
    get_request_row(&conn, &id)
}

/// 「保存」= 更新已有请求（req_type/credential_json 传值时同时更新）
#[tauri::command]
pub fn save_request(
    db: State<Db>,
    id: String,
    name: String,
    config_json: serde_json::Value,
    credential_source_id: Option<String>,
    credential_json: Option<serde_json::Value>,
    req_type: Option<String>,
) -> CmdResult<RequestRecord> {
    let name = non_empty(&name)?;
    if let Some(rt) = &req_type {
        if !matches!(rt.as_str(), "http" | "sse" | "grpc") {
            return Err(AppError::Other(format!("不支持的请求类型：{rt}")));
        }
    }
    let conn = conn(&db);
    let now = now_ms();
    let n = conn.execute(
        "UPDATE requests SET name = ?1, config_json = ?2, credential_source_id = ?3, credential_json = ?4, type = COALESCE(?5, type), updated_at = ?6 WHERE id = ?7",
        params![
            name,
            config_json.to_string(),
            credential_source_id,
            credential_json.map(|v| v.to_string()),
            req_type,
            now,
            id
        ],
    )?;
    if n == 0 {
        return Err(AppError::Other("请求不存在".into()));
    }
    get_request_row(&conn, &id)
}

#[tauri::command]
pub fn delete_request(db: State<Db>, id: String) -> CmdResult<()> {
    let conn = conn(&db);
    conn.execute("DELETE FROM requests WHERE id = ?1", params![id])?;
    Ok(())
}

#[tauri::command]
pub fn move_request(
    db: State<Db>,
    id: String,
    folder_id: Option<String>,
    target_collection_id: Option<String>,
) -> CmdResult<()> {
    let conn = conn(&db);
    let collection_id: String = conn
        .query_row(
            "SELECT collection_id FROM requests WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::Other("请求不存在".into()))?;
    // 跨集合移动：target_collection_id 提供时切换集合（Postman 语义：拖到别的集合 = 移过去）
    let dest_collection = match &target_collection_id {
        Some(cid) => {
            let exists: Option<String> = conn
                .query_row(
                    "SELECT id FROM collections WHERE id = ?1",
                    params![cid],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_none() {
                return Err(AppError::Other("目标集合不存在".into()));
            }
            cid.clone()
        }
        None => collection_id.clone(),
    };
    if let Some(fid) = &folder_id {
        let target: Option<String> = conn
            .query_row(
                "SELECT collection_id FROM folders WHERE id = ?1",
                params![fid],
                |r| r.get(0),
            )
            .optional()?;
        if target.as_deref() != Some(dest_collection.as_str()) {
            return Err(AppError::Other("目标文件夹不属于目标集合".into()));
        }
    } else if target_collection_id.is_some() {
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM collections WHERE id = ?1",
                params![dest_collection],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Err(AppError::Other("目标集合不存在".into()));
        }
    }
    let now = now_ms();
    let sort_order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM requests WHERE collection_id = ?1 AND folder_id IS ?2",
        params![dest_collection, folder_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "UPDATE requests SET collection_id = ?1, folder_id = ?2, sort_order = ?3, updated_at = ?4 WHERE id = ?5",
        params![dest_collection, folder_id, sort_order, now, id],
    )?;
    Ok(())
}

/// 移动文件夹：target_folder_id = 目标父文件夹（null = 顶层）；
/// target_collection_id 提供时跨集合移动（整个子树连同其下请求级联换集合），禁止移入自身子树
#[tauri::command]
pub fn move_folder(
    db: State<Db>,
    id: String,
    target_folder_id: Option<String>,
    target_collection_id: Option<String>,
) -> CmdResult<()> {
    let mut conn = conn(&db);
    let collection_id: String = conn
        .query_row(
            "SELECT collection_id FROM folders WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::Other("文件夹不存在".into()))?;
    let dest_collection = match &target_collection_id {
        Some(cid) => {
            let exists: Option<String> = conn
                .query_row(
                    "SELECT id FROM collections WHERE id = ?1",
                    params![cid],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_none() {
                return Err(AppError::Other("目标集合不存在".into()));
            }
            cid.clone()
        }
        None => collection_id.clone(),
    };
    if let Some(tid) = &target_folder_id {
        if tid == &id {
            return Err(AppError::Other("不能移动到自身".into()));
        }
        let target: Option<String> = conn
            .query_row(
                "SELECT collection_id FROM folders WHERE id = ?1",
                params![tid],
                |r| r.get(0),
            )
            .optional()?;
        if target.as_deref() != Some(dest_collection.as_str()) {
            return Err(AppError::Other("目标文件夹不属于目标集合".into()));
        }
        // 沿目标的 parent 链回溯：途中遇到 id = 目标在 id 子树内，禁止（防环）
        let mut cur = target_folder_id.clone();
        let mut hops = 0;
        while let Some(cid) = cur {
            if cid == id {
                return Err(AppError::Other("不能移动到自己的子文件夹内".into()));
            }
            if hops > 32 {
                break;
            }
            cur = conn
                .query_row(
                    "SELECT parent_id FROM folders WHERE id = ?1",
                    params![cid],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten();
            hops += 1;
        }
    }
    let now = now_ms();
    // 写入段包事务：文件夹本体 + 子树级联必须原子成功（否则部分提交会把子孙留在旧集合）
    let tx = conn.transaction()?;
    let sort_order: i64 = tx.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM folders WHERE collection_id = ?1 AND parent_id IS ?2",
        params![dest_collection, target_folder_id],
        |r| r.get(0),
    )?;
    tx.execute(
        "UPDATE folders SET collection_id = ?1, parent_id = ?2, sort_order = ?3, updated_at = ?4 WHERE id = ?5",
        params![dest_collection, target_folder_id, sort_order, now, id],
    )?;
    if dest_collection != collection_id {
        // 跨集合：子树里所有后代文件夹与其下请求级联换集合（CTE 收集子树）
        // 注意递归项 JOIN 不给 sub 起别名——起了别名原名即失效（no such column: sub.id 教训）
        tx.execute(
            "WITH RECURSIVE sub(id) AS (
                SELECT id FROM folders WHERE id = ?1
                UNION ALL
                SELECT f.id FROM folders f JOIN sub ON f.parent_id = sub.id
            ) UPDATE folders SET collection_id = ?2, updated_at = ?3 WHERE id IN (SELECT id FROM sub WHERE id != ?1)",
            params![id, dest_collection, now],
        )?;
        tx.execute(
            "WITH RECURSIVE sub(id) AS (
                SELECT id FROM folders WHERE id = ?1
                UNION ALL
                SELECT f.id FROM folders f JOIN sub ON f.parent_id = sub.id
            ) UPDATE requests SET collection_id = ?2, updated_at = ?3 WHERE folder_id IN (SELECT id FROM sub)",
            params![id, dest_collection, now],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// 同层级同类节点重排：ordered_ids 为该范围内该类型的完整新顺序
#[tauri::command]
pub fn reorder(
    db: State<Db>,
    kind: String,
    collection_id: String,
    folder_id: Option<String>,
    ordered_ids: Vec<String>,
) -> CmdResult<()> {
    let conn = conn(&db);
    let now = now_ms();
    for (i, id) in ordered_ids.iter().enumerate() {
        let n = match kind.as_str() {
            "folder" => conn.execute(
                "UPDATE folders SET sort_order = ?1, updated_at = ?2 WHERE id = ?3 AND collection_id = ?4 AND parent_id IS ?5",
                params![i as i64, now, id, collection_id, folder_id],
            )?,
            "request" => conn.execute(
                "UPDATE requests SET sort_order = ?1, updated_at = ?2 WHERE id = ?3 AND collection_id = ?4 AND folder_id IS ?5",
                params![i as i64, now, id, collection_id, folder_id],
            )?,
            _ => return Err(AppError::Other("未知节点类型".into())),
        };
        if n == 0 {
            return Err(AppError::Other("排序目标不属于目标范围".into()));
        }
    }
    Ok(())
}

// ---------- 设置 ----------

#[tauri::command]
pub fn settings_get(db: State<Db>, key: String) -> CmdResult<Option<String>> {
    let conn = conn(&db);
    let v = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(v)
}

#[tauri::command]
pub fn settings_set(db: State<Db>, key: String, value: String) -> CmdResult<()> {
    let conn = conn(&db);
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

// ---------- 发送（阶段 B 核心） ----------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: i64,
    pub request_id: String,
    pub status_code: Option<u16>,
    pub status_text: Option<String>,
    pub duration_ms: u64,
    pub error: Option<String>,
    pub created_at: i64,
}

fn record_history(db: &State<Db>, request_id: &str, spec: &SendSpec, dto: &ResponseDto) {
    let Ok(conn) = db.0.lock() else { return };
    let snapshot = serde_json::to_string(spec).unwrap_or_else(|_| "{}".into());
    let _ = conn.execute(
        "INSERT INTO history (request_id, snapshot_json, status_code, duration_ms, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            request_id,
            snapshot,
            dto.status.unwrap_or(0),
            dto.time_ms,
            now_ms()
        ],
    );
    // PRD：全局 200 条、单请求 50 条
    let _ = conn.execute(
        "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY id DESC LIMIT 200)",
        [],
    );
    let _ = conn.execute(
        "DELETE FROM history WHERE request_id = ?1 AND id NOT IN (SELECT id FROM history WHERE request_id = ?1 ORDER BY id DESC LIMIT 50)",
        params![request_id],
    );
}

#[tauri::command]
pub async fn send_http_request(
    db: State<'_, Db>,
    key: State<'_, crate::crypto::MasterKey>,
    cancels: State<'_, Cancels>,
    request_id: String,
    spec: SendSpec,
    // 响应为 text/event-stream 时逐事件实时推送（前端 SSE 时间线）；普通响应后端自动忽略
    channel: tauri::ipc::Channel<serde_json::Value>,
) -> CmdResult<ResponseDto> {
    // 凭证解析（同步快查，锁不跨 await）：方案 A + host 匹配
    let final_url = crate::http_client::build_url(&spec.url, &spec.query).unwrap_or_else(|_| spec.url.clone());
    let (inj_headers, inj_cookie, inj_dto) = {
        let conn = db.0.lock().unwrap();
        let inj = crate::credential::resolve_for_request(&conn, key.inner(), &request_id)
            .unwrap_or(crate::credential::Injection::None_);
        let mut meta = inj.to_dto();
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut cookie: Option<String> = None;
        if let crate::credential::Injection::Plan { header, cookie: ck, cred_host, .. } = &inj {
            if let Some((k, v)) = header {
                headers.push((k.clone(), v.clone()));
            }
            if let Some(ckv) = ck {
                let target_host = url::Url::parse(&final_url).ok().and_then(|u| u.host_str().map(|h| h.to_string()));
                let host_match = match (&target_host, cred_host) {
                    (Some(th), Some(ch)) => th.eq_ignore_ascii_case(ch),
                    (Some(_), None) => true, // 老凭证无 host 记录：放行
                    _ => false,
                };
                if host_match {
                    cookie = Some(ckv.clone());
                    meta.cookie_applied = true;
                }
            }
        }
        (headers, cookie, meta)
    };

    let token = tokio_util::sync::CancellationToken::new();
    cancels
        .0
        .lock()
        .unwrap()
        .insert(request_id.clone(), token.clone());

    let start = std::time::Instant::now();
    let mut timing = crate::http_client::TimingDto::default();
    let outcome = tokio::select! {
        r = perform(&spec, &inj_headers, inj_cookie.as_deref(), &mut timing, Some(&channel)) => r,
        _ = token.cancelled() => Err(AppError::Other("__cancelled__".into())),
    };
    let time_ms = start.elapsed().as_millis() as u64;
    cancels.0.lock().unwrap().remove(&request_id);

    let mut dto = match outcome {
        Ok(mut d) => {
            d.time_ms = time_ms;
            d.timing = Some(timing);
            d
        }
        Err(AppError::Other(m)) if m == "__cancelled__" => {
            // 取消不记历史
            return Ok(ResponseDto {
                cancelled: true,
                time_ms,
                injection: Some(inj_dto),
                ..Default::default()
            });
        }
        Err(e) => {
            let dto = ResponseDto {
                error: Some(e.to_string()),
                time_ms,
                injection: Some(inj_dto),
                ..Default::default()
            };
            record_history(&db, &request_id, &spec, &dto);
            return Ok(dto);
        }
    };

    // 凭证源：发送成功后提取并更新（仅 2xx；取不到值保留旧凭证）
    dto.injection = Some(inj_dto);
    extract_credential_if_source(&db, &key, &request_id, &spec, &mut dto);

    record_history(&db, &request_id, &spec, &dto);
    Ok(dto)
}

/// 前端「另存响应」：路径来自系统保存对话框（dialog.save），内容由前端给定
#[tauri::command]
pub fn save_text_file(path: String, contents: String) -> CmdResult<u64> {
    let bytes = contents.into_bytes();
    let n = bytes.len() as u64;
    std::fs::write(&path, bytes).map_err(|e| AppError::Other(format!("写入文件失败（{path}）：{e}")))?;
    Ok(n)
}

/// 请求是凭证源时，从 2xx 响应提取 token/cookie 更新凭证库（AES-GCM 加密落库）
fn extract_credential_if_source(
    db: &State<Db>,
    key: &State<'_, crate::crypto::MasterKey>,
    request_id: &str,
    spec: &SendSpec,
    dto: &mut ResponseDto,
) {
    let cfg = {
        let conn = db.0.lock().unwrap();
        conn.query_row(
            "SELECT credential_json FROM requests WHERE id = ?1",
            params![request_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()
        .ok()
        .flatten()
        .flatten()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| crate::credential::read_cred_config(Some(&v)))
    };
    let Some(cfg) = cfg else { return };
    if !(dto.ok && dto.status.map(|s| (200..300).contains(&s)).unwrap_or(false)) {
        dto.credential_notice = Some("登录响应非 2xx，凭证未更新".into());
        return;
    }
    let mut token: Option<String> = None;
    let mut token_failed = false;
    if cfg.token.enabled && !cfg.token.json_path.is_empty() {
        let parsed: Option<serde_json::Value> = serde_json::from_str(&dto.body_text).ok();
        let found = parsed
            .as_ref()
            .and_then(|v| crate::credential::json_path_get(v, &cfg.token.json_path))
            .and_then(crate::credential::value_to_string);
        match found {
            Some(t) if !t.trim().is_empty() && t != "null" => token = Some(t),
            _ => token_failed = true,
        }
    }
    let cookies = if cfg.cookies.enabled {
        crate::credential::capture_cookies(&dto.headers)
    } else {
        None
    };
    let host = url::Url::parse(&final_url(spec)).ok().and_then(|u| u.host_str().map(|h| h.to_string()));

    if token.is_none() && cookies.is_none() {
        dto.credential_notice = Some(if token_failed {
            "凭证提取失败：jsonPath 取不到值（旧凭证保留）".into()
        } else {
            "凭证提取配置未命中任何值".into()
        });
        return;
    }
    let conn = db.0.lock().unwrap();
    match crate::credential::upsert_credential(
        &conn,
        key.inner(),
        request_id,
        token.as_deref(),
        cookies.as_deref(),
        host.as_deref(),
    ) {
        Ok(_) => {
            let mut parts: Vec<String> = Vec::new();
            if token.is_some() {
                parts.push("token".into());
            }
            if cookies.is_some() {
                parts.push("cookie".into());
            }
            dto.credential_notice = Some(format!("凭证已捕获并更新（{}）", parts.join(" + ")));
        }
        Err(e) => dto.credential_notice = Some(format!("凭证写入失败：{e}")),
    }
}

fn final_url(spec: &SendSpec) -> String {
    crate::http_client::build_url(&spec.url, &spec.query).unwrap_or_else(|_| spec.url.clone())
}

/// 注入预览（前端凭证 tab / 编辑页可视化，与发送同源）
#[tauri::command]
pub fn preview_injection(
    db: State<Db>,
    key: State<'_, crate::crypto::MasterKey>,
    request_id: String,
) -> CmdResult<crate::credential::InjectionDto> {
    let conn = db.0.lock().unwrap();
    let inj = crate::credential::resolve_for_request(&conn, key.inner(), &request_id)
        .unwrap_or(crate::credential::Injection::None_);
    Ok(inj.to_dto())
}

/// 凭证源自身状态（是否已捕获、捕获时间）
#[tauri::command]
pub fn get_credential_info(
    db: State<Db>,
    key: State<'_, crate::crypto::MasterKey>,
    request_id: String,
) -> CmdResult<Option<crate::credential::StoredCredential>> {
    let conn = db.0.lock().unwrap();
    Ok(crate::credential::get_credential(&conn, key.inner(), &request_id))
}

// ---------- gRPC（阶段 D） ----------

#[tauri::command]
pub fn grpc_list_services(proto_source: String) -> CmdResult<Vec<crate::grpc::ServiceInfo>> {
    crate::grpc::list_services(&proto_source)
}

#[tauri::command]
pub async fn grpc_invoke(
    db: State<'_, Db>,
    key: State<'_, crate::crypto::MasterKey>,
    cancels: State<'_, Cancels>,
    request_id: String,
    spec: crate::grpc::GrpcSpec,
) -> CmdResult<crate::grpc::GrpcResultDto> {
    // metadata 凭证注入（方案 A；Cookie 不适用于 gRPC）
    let inj_meta: Vec<(String, String)> = {
        let conn = db.0.lock().unwrap();
        match crate::credential::resolve_for_request(&conn, key.inner(), &request_id)
            .unwrap_or(crate::credential::Injection::None_)
        {
            crate::credential::Injection::Plan { header: Some((k, v)), .. } => vec![(k, v)],
            _ => Vec::new(),
        }
    };

    let token = tokio_util::sync::CancellationToken::new();
    cancels
        .0
        .lock()
        .unwrap()
        .insert(request_id.clone(), token.clone());

    let start = std::time::Instant::now();
    let outcome = tokio::select! {
        r = crate::grpc::do_invoke(&spec, &inj_meta) => r,
        _ = token.cancelled() => Err(AppError::Other("__cancelled__".into())),
    };
    let time_ms = start.elapsed().as_millis() as u64;
    cancels.0.lock().unwrap().remove(&request_id);

    let mut dto = match outcome {
        Ok(mut d) => {
            d.time_ms = time_ms;
            d
        }
        Err(AppError::Other(m)) if m == "__cancelled__" => {
            return Ok(crate::grpc::GrpcResultDto {
                cancelled: true,
                time_ms,
                ..Default::default()
            });
        }
        Err(e) => {
            return Ok(crate::grpc::GrpcResultDto {
                error: Some(e.to_string()),
                time_ms,
                ..Default::default()
            });
        }
    };

    // 历史落盘（复用 history 表；snapshot 带 kind=grpc）
    if let Ok(conn) = db.0.lock() {
        let snapshot = serde_json::json!({ "kind": "grpc", "spec": spec });
        let _ = conn.execute(
            "INSERT INTO history (request_id, snapshot_json, status_code, duration_ms, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![request_id, snapshot.to_string(), dto.grpc_status.unwrap_or(-1), dto.time_ms, now_ms()],
        );
        let _ = conn.execute(
            "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY id DESC LIMIT 200)",
            [],
        );
    }
    dto.injection = None;
    Ok(dto)
}

#[tauri::command]
pub fn cancel_http_request(cancels: State<Cancels>, request_id: String) -> CmdResult<bool> {
    let mut map = cancels.0.lock().unwrap();
    if let Some(token) = map.remove(&request_id) {
        token.cancel();
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub fn get_history(
    db: State<Db>,
    request_id: String,
    limit: Option<u32>,
) -> CmdResult<Vec<HistoryEntry>> {
    let conn = conn(&db);
    let limit = limit.unwrap_or(20).min(50);
    let mut stmt = conn.prepare(
        "SELECT id, request_id, status_code, duration_ms, created_at FROM history
         WHERE request_id = ?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![request_id, limit], |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                request_id: r.get(1)?,
                status_code: r.get(2)?,
                status_text: None,
                duration_ms: r.get::<_, i64>(3)?.max(0) as u64,
                error: None,
                created_at: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 复制为 curl（实际发送语义）
#[tauri::command]
pub fn build_curl_command(spec: SendSpec) -> CmdResult<String> {
    crate::curl_builder::build_curl(&spec).map_err(AppError::Other)
}

/// SSE 流式开始：连接后经 Channel 推事件；停止走 cancel_http_request（同一令牌注册表）
#[tauri::command]
pub async fn sse_start(
    channel: tauri::ipc::Channel<serde_json::Value>,
    cancels: State<'_, Cancels>,
    request_id: String,
    spec: SendSpec,
) -> CmdResult<String> {
    if spec.url.trim().is_empty() {
        return Err(AppError::Other("URL 不能为空".into()));
    }
    let token = tokio_util::sync::CancellationToken::new();
    cancels
        .0
        .lock()
        .unwrap()
        .insert(request_id.clone(), token.clone());
    tauri::async_runtime::spawn(async move {
        crate::sse::sse_start(channel, token, spec).await;
    });
    Ok("started".into())
}

/// 导入 Postman Collection v2.1（粘贴 JSON），整树入库为新集合（auth 映射为集合级静态凭证）
#[tauri::command]
pub fn import_postman(
    db: State<Db>,
    key: State<'_, crate::crypto::MasterKey>,
    json: String,
) -> CmdResult<ImportResult> {
    let root: serde_json::Value = serde_json::from_str(json.trim())
        .map_err(|e| AppError::Other(format!("JSON 解析失败：{e}")))?;
    let name = root
        .get("info")
        .and_then(|i| i.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("导入的集合")
        .to_string();
    let conn = conn(&db);
    let result = crate::import_postman::import_collection(&conn, key.inner(), &name, &root)
        .map_err(AppError::Other)?;
    Ok(result)
}

// ---------- 应用 ----------

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    // 窗口位置/大小由 window-state 插件在窗口关闭/退出时自动保存
    app.exit(0);
}
