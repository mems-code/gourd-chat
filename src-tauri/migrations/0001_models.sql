-- M2：模型列表缓存（设计文档 6.1、8）
CREATE TABLE models (
  server_origin TEXT NOT NULL,
  user_id       INTEGER NOT NULL,
  id            TEXT NOT NULL,
  owned_by      TEXT,
  fetched_at    INTEGER NOT NULL,
  PRIMARY KEY (server_origin, user_id, id)
);
