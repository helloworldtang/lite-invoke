-- LiteInvoke 迁移 001：初始 schema（PRD §7，字段语义对齐 Postman v2.1 便于导出）

CREATE TABLE collections (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  remote_id TEXT,
  remote_updated_at INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE folders (
  id TEXT PRIMARY KEY,
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  parent_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX idx_folders_scope ON folders(collection_id, parent_id);

CREATE TABLE requests (
  id TEXT PRIMARY KEY,
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  folder_id TEXT REFERENCES folders(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  type TEXT NOT NULL DEFAULT 'http' CHECK (type IN ('http', 'sse', 'grpc')),
  sort_order INTEGER NOT NULL DEFAULT 0,
  config_json TEXT NOT NULL,
  credential_json TEXT,
  credential_source_id TEXT REFERENCES requests(id) ON DELETE SET NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX idx_requests_scope ON requests(collection_id, folder_id);

CREATE TABLE credentials (
  source_request_id TEXT PRIMARY KEY REFERENCES requests(id) ON DELETE CASCADE,
  token_value_enc BLOB,
  cookies_enc BLOB,
  obtained_at INTEGER,
  updated_at INTEGER
);

CREATE TABLE history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id TEXT,
  snapshot_json TEXT NOT NULL,
  status_code INTEGER,
  duration_ms INTEGER,
  created_at INTEGER NOT NULL
);
CREATE INDEX idx_history_request ON history(request_id, created_at);

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
