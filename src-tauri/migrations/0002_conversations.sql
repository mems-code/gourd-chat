-- M4：会话和消息（设计文档 8）
CREATE TABLE conversations (
  id            TEXT PRIMARY KEY,
  server_origin TEXT NOT NULL,
  user_id       INTEGER NOT NULL,
  title         TEXT NOT NULL DEFAULT '新对话',
  model_id      TEXT,
  system_prompt TEXT,
  pinned        INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  deleted_at    INTEGER
);
CREATE INDEX idx_conv_owner ON conversations(server_origin, user_id, updated_at DESC);

CREATE TABLE messages (
  id               TEXT PRIMARY KEY,
  conversation_id  TEXT NOT NULL REFERENCES conversations(id),
  role             TEXT NOT NULL,
  parts            TEXT NOT NULL,
  model_id         TEXT,
  status           TEXT NOT NULL,
  error            TEXT,
  usage_prompt     INTEGER,
  usage_completion INTEGER,
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL,
  deleted_at       INTEGER
);
CREATE INDEX idx_msg_conv ON messages(conversation_id, created_at);
