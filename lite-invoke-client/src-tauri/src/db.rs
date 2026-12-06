use crate::util::{next_id, now_ms};
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

pub struct Db(pub Mutex<Connection>);

const SQL_V1: &str = include_str!("../migrations/001_init.sql");
const SQL_V2: &str = "ALTER TABLE credentials ADD COLUMN payload TEXT;\nALTER TABLE credentials ADD COLUMN host TEXT;\nALTER TABLE credentials ADD COLUMN obtained_note TEXT;";
const SQL_V3: &str = "ALTER TABLE credentials ADD COLUMN cipher TEXT;";
const SQL_V4: &str = "ALTER TABLE collections ADD COLUMN headers_json TEXT NOT NULL DEFAULT '[]';";

pub fn init(app: &AppHandle) -> Result<Db, Box<dyn std::error::Error>> {
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let conn = Connection::open(dir.join("liteinvoke.db"))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrate(&conn)?;
    seed_default_collection(&conn)?;
    Ok(Db(Mutex::new(conn)))
}

/// user_version 手写迁移：v1 初始 schema；v2 credentials 运行态列；v3 cipher（AES-GCM 密文）；v4 集合级 headers
fn migrate(conn: &Connection) -> Result<(), rusqlite::Error> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        conn.execute_batch(SQL_V1)?;
        conn.pragma_update(None, "user_version", 1)?;
    }
    if version < 2 {
        conn.execute_batch(SQL_V2)?;
        conn.pragma_update(None, "user_version", 2)?;
    }
    if version < 3 {
        conn.execute_batch(SQL_V3)?;
        conn.pragma_update(None, "user_version", 3)?;
    }
    if version < 4 {
        conn.execute_batch(SQL_V4)?;
        conn.pragma_update(None, "user_version", 4)?;
    }
    Ok(())
}

/// 兜底默认集合：仅「从未种子化且当前没有任何集合」时创建「默认集合」。
/// 种子标记存 settings.default_collection_id；用户事后删掉默认集合不重建。
fn seed_default_collection(conn: &Connection) -> Result<(), rusqlite::Error> {
    let seeded: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'default_collection_id'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if seeded.is_some() {
        return Ok(());
    }
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM collections", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    let id = next_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO collections (id, name, description, created_at, updated_at) VALUES (?1, '默认集合', '', ?2, ?2)",
        params![id, now],
    )?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('default_collection_id', ?1)",
        params![id],
    )?;
    Ok(())
}
