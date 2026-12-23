//! 本地 SQLite（设计文档 8）。只有 Rust 读写，前端通过命令访问。

use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, params};

use crate::error::{AppError, AppResult};
use crate::relay::models::ModelInfo;

/// 按顺序执行，序号就是执行后的 `PRAGMA user_version`
const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_models.sql")];

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

fn db_err(e: rusqlite::Error) -> AppError {
    AppError::Internal(format!("本地数据库出错：{e}"))
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| AppError::Internal(format!("无法创建数据目录：{e}")))?;
        }
        Self::init(Connection::open(path).map_err(db_err)?)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory().map_err(db_err)?)
    }

    fn init(mut conn: Connection) -> AppResult<Self> {
        // journal_mode 会返回一行结果，不能用 pragma_update
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(())).map_err(db_err)?;
        conn.pragma_update(None, "foreign_keys", true).map_err(db_err)?;
        migrate(&mut conn).map_err(db_err)?;
        Ok(Db { conn: Arc::new(Mutex::new(conn)) })
    }

    /// 在阻塞线程池里拿连接执行
    async fn run<T, F>(&self, f: F) -> AppResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        let conn = self.conn.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut guard = conn.lock().map_err(|_| AppError::Internal("本地数据库锁已损坏".into()))?;
            f(&mut guard).map_err(db_err)
        })
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    }

    pub async fn list_models(&self, origin: &str, user_id: i64) -> AppResult<Vec<ModelInfo>> {
        let origin = origin.to_owned();
        self.run(move |c| {
            let mut stmt = c.prepare(
                "SELECT id, COALESCE(owned_by, '') FROM models WHERE server_origin = ?1 AND user_id = ?2 ORDER BY id",
            )?;
            stmt.query_map(params![origin, user_id], |r| Ok(ModelInfo { id: r.get(0)?, owned_by: r.get(1)? }))?
                .collect()
        })
        .await
    }

    /// 整体替换某账号的模型缓存
    pub async fn replace_models(&self, origin: &str, user_id: i64, models: &[ModelInfo]) -> AppResult<()> {
        let origin = origin.to_owned();
        let models = models.to_vec();
        self.run(move |c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM models WHERE server_origin = ?1 AND user_id = ?2", params![origin, user_id])?;
            let now = now_millis();
            {
                let mut stmt = tx.prepare(
                    "INSERT OR REPLACE INTO models (server_origin, user_id, id, owned_by, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                for m in &models {
                    stmt.execute(params![origin, user_id, m.id, m.owned_by, now])?;
                }
            }
            tx.commit()
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str) -> ModelInfo {
        ModelInfo { id: id.into(), owned_by: "x".into() }
    }

    #[tokio::test]
    async fn models_cache_is_per_account() {
        let db = Db::open_in_memory().unwrap();
        db.replace_models("https://a.com", 1, &[m("gpt-5"), m("claude-x")]).await.unwrap();
        db.replace_models("https://a.com", 2, &[m("gemini-3")]).await.unwrap();
        let ids = |v: Vec<ModelInfo>| v.into_iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids(db.list_models("https://a.com", 1).await.unwrap()), ["claude-x", "gpt-5"]);
        db.replace_models("https://a.com", 1, &[m("gpt-6")]).await.unwrap();
        assert_eq!(ids(db.list_models("https://a.com", 1).await.unwrap()), ["gpt-6"]);
        assert_eq!(ids(db.list_models("https://a.com", 2).await.unwrap()), ["gemini-3"]);
        assert!(db.list_models("https://b.com", 1).await.unwrap().is_empty());
    }
}
