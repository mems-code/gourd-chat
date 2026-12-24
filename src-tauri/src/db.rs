//! 本地 SQLite（设计文档 8）。只有 Rust 读写，前端通过命令访问。

use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::relay::chat::ChatMessage;
use crate::relay::models::ModelInfo;

/// 按顺序执行，序号就是执行后的 `PRAGMA user_version`
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_models.sql"),
    include_str!("../migrations/0002_conversations.sql"),
];

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

fn db_err(e: rusqlite::Error) -> AppError {
    AppError::Internal(format!("本地数据库出错：{e}"))
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        db_err(e)
    }
}

pub fn now_millis() -> i64 {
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
        // 上次异常退出时没写完的回答
        conn.execute("UPDATE messages SET status = 'stopped' WHERE status = 'streaming'", []).map_err(db_err)?;
        Ok(Db { conn: Arc::new(Mutex::new(conn)) })
    }

    /// 在阻塞线程池里拿连接执行
    async fn run<T, F>(&self, f: F) -> AppResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> AppResult<T> + Send + 'static,
    {
        let conn = self.conn.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut guard = conn.lock().map_err(|_| AppError::Internal("本地数据库锁已损坏".into()))?;
            f(&mut guard)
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
            let rows = stmt.query_map(params![origin, user_id], |r| Ok(ModelInfo { id: r.get(0)?, owned_by: r.get(1)? }))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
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
            Ok(tx.commit()?)
        })
        .await
    }
}

/// 数据归属：由 Rust 从登录态取，前端不传（设计文档 8）
#[derive(Debug, Clone)]
pub struct Owner {
    pub origin: String,
    pub user_id: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub model_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 消息分段（设计文档 8）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Reasoning { text: String },
    Text { text: String },
}

/// 生成结束时写入的内容
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MsgError {
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Usage {
    pub prompt: u64,
    pub completion: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StoredMessage {
    pub id: String,
    pub role: String,
    pub parts: Vec<Part>,
    pub model_id: Option<String>,
    pub status: String,
    pub error: Option<MsgError>,
    pub usage: Option<Usage>,
    pub created_at: i64,
}

/// 开始一次生成后的结果
#[derive(Debug)]
pub struct ChatBegin {
    pub user_message_id: Option<String>,
    pub assistant_message_id: String,
    /// 发给模型的历史
    pub history: Vec<ChatMessage>,
    /// 这次请求改了会话标题
    pub title_changed: bool,
}

pub const DEFAULT_TITLE: &str = "新对话";
const TITLE_CHARS: usize = 30;

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// 第一条用户消息的前 30 个字符，换行压成空格
pub fn title_from(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = flat.chars().take(TITLE_CHARS).collect();
    if t.is_empty() { DEFAULT_TITLE.to_owned() } else { t }
}

pub fn parts_from(reasoning: &str, text: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    if !reasoning.is_empty() {
        parts.push(Part::Reasoning { text: reasoning.to_owned() });
    }
    if !text.is_empty() {
        parts.push(Part::Text { text: text.to_owned() });
    }
    parts
}

fn text_of(parts: &[Part]) -> String {
    parts.iter().filter_map(|p| if let Part::Text { text } = p { Some(text.as_str()) } else { None }).collect()
}

fn not_found() -> AppError {
    AppError::InvalidInput("会话不存在或已删除".into())
}

/// LIKE 里把 %、_、\ 当普通字符
fn like_pattern(keyword: &str) -> String {
    let mut p = String::from("%");
    for c in keyword.chars() {
        if matches!(c, '%' | '_' | '\\') {
            p.push('\\');
        }
        p.push(c);
    }
    p.push('%');
    p
}

fn conv_row(r: &rusqlite::Row) -> rusqlite::Result<Conversation> {
    Ok(Conversation { id: r.get(0)?, title: r.get(1)?, model_id: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)? })
}

const CONV_COLS: &str = "id, title, model_id, created_at, updated_at";

/// 会话属于当前账号且没删除时返回 system_prompt
fn check_conv(tx: &Connection, owner: &Owner, id: &str) -> AppResult<Option<String>> {
    tx.query_row(
        "SELECT system_prompt FROM conversations WHERE id = ?1 AND server_origin = ?2 AND user_id = ?3 AND deleted_at IS NULL",
        params![id, owner.origin, owner.user_id],
        |r| r.get::<_, Option<String>>(0),
    )
    .optional()?
    .ok_or_else(not_found)
}

fn read_messages(c: &Connection, conv_id: &str) -> AppResult<Vec<StoredMessage>> {
    let mut stmt = c.prepare(
        "SELECT id, role, parts, model_id, status, error, usage_prompt, usage_completion, created_at
         FROM messages WHERE conversation_id = ?1 AND deleted_at IS NULL ORDER BY created_at, rowid",
    )?;
    let rows = stmt.query_map(params![conv_id], |r| {
        let parts: String = r.get(2)?;
        let error: Option<String> = r.get(5)?;
        let prompt: Option<i64> = r.get(6)?;
        let completion: Option<i64> = r.get(7)?;
        Ok(StoredMessage {
            id: r.get(0)?,
            role: r.get(1)?,
            parts: serde_json::from_str(&parts).unwrap_or_default(),
            model_id: r.get(3)?,
            status: r.get(4)?,
            error: error.and_then(|e| serde_json::from_str(&e).ok()),
            usage: match (prompt, completion) {
                (Some(p), Some(c)) => Some(Usage { prompt: p as u64, completion: c as u64 }),
                _ => None,
            },
            created_at: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn insert_message(tx: &Transaction, conv_id: &str, role: &str, parts: &[Part], model: Option<&str>, status: &str, now: i64) -> AppResult<String> {
    let id = new_id();
    tx.execute(
        "INSERT INTO messages (id, conversation_id, role, parts, model_id, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![id, conv_id, role, serde_json::to_string(parts).unwrap_or_else(|_| "[]".into()), model, status, now],
    )?;
    Ok(id)
}

impl Db {
    /// 当前账号的会话，按最后更新时间倒序。`keyword` 只匹配标题。
    pub async fn conv_list(&self, owner: Owner, keyword: Option<String>) -> AppResult<Vec<Conversation>> {
        self.run(move |c| {
            let kw = keyword.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty());
            let sql = format!(
                "SELECT {CONV_COLS} FROM conversations
                 WHERE server_origin = ?1 AND user_id = ?2 AND deleted_at IS NULL
                   AND (?3 IS NULL OR title LIKE ?3 ESCAPE '\\')
                 ORDER BY updated_at DESC, rowid DESC"
            );
            let mut stmt = c.prepare(&sql)?;
            let rows = stmt.query_map(params![owner.origin, owner.user_id, kw.as_deref().map(like_pattern)], conv_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn conv_create(&self, owner: Owner, model_id: Option<String>) -> AppResult<Conversation> {
        self.run(move |c| {
            let now = now_millis();
            let conv = Conversation { id: new_id(), title: DEFAULT_TITLE.into(), model_id, created_at: now, updated_at: now };
            c.execute(
                "INSERT INTO conversations (id, server_origin, user_id, title, model_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![conv.id, owner.origin, owner.user_id, conv.title, conv.model_id, now],
            )?;
            Ok(conv)
        })
        .await
    }

    pub async fn conv_rename(&self, owner: Owner, id: String, title: String) -> AppResult<()> {
        let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() || title.chars().count() > 100 {
            return Err(AppError::InvalidInput("标题不能为空，且不超过 100 个字".into()));
        }
        self.run(move |c| {
            let n = c.execute(
                "UPDATE conversations SET title = ?1, updated_at = ?2
                 WHERE id = ?3 AND server_origin = ?4 AND user_id = ?5 AND deleted_at IS NULL",
                params![title, now_millis(), id, owner.origin, owner.user_id],
            )?;
            if n == 0 { Err(not_found()) } else { Ok(()) }
        })
        .await
    }

    /// 只记录模型，不改 updated_at，避免切换模型就把会话顶到最前
    pub async fn conv_set_model(&self, owner: Owner, id: String, model_id: String) -> AppResult<()> {
        self.run(move |c| {
            let n = c.execute(
                "UPDATE conversations SET model_id = ?1
                 WHERE id = ?2 AND server_origin = ?3 AND user_id = ?4 AND deleted_at IS NULL",
                params![model_id, id, owner.origin, owner.user_id],
            )?;
            if n == 0 { Err(not_found()) } else { Ok(()) }
        })
        .await
    }

    /// 软删除会话和它的消息
    pub async fn conv_delete(&self, owner: Owner, id: String) -> AppResult<()> {
        self.run(move |c| {
            let tx = c.transaction()?;
            check_conv(&tx, &owner, &id)?;
            let now = now_millis();
            tx.execute("UPDATE conversations SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2", params![now, id])?;
            tx.execute(
                "UPDATE messages SET deleted_at = ?1, updated_at = ?1 WHERE conversation_id = ?2 AND deleted_at IS NULL",
                params![now, id],
            )?;
            Ok(tx.commit()?)
        })
        .await
    }

    pub async fn msg_list(&self, owner: Owner, conversation_id: String) -> AppResult<Vec<StoredMessage>> {
        self.run(move |c| {
            check_conv(c, &owner, &conversation_id)?;
            read_messages(c, &conversation_id)
        })
        .await
    }

    /// 软删除一条消息（重新生成时用）。正在生成的消息不能删。
    pub async fn msg_delete(&self, owner: Owner, id: String) -> AppResult<()> {
        self.run(move |c| {
            let n = c.execute(
                "UPDATE messages SET deleted_at = ?1, updated_at = ?1
                 WHERE id = ?2 AND deleted_at IS NULL AND status != 'streaming' AND conversation_id IN
                   (SELECT id FROM conversations WHERE server_origin = ?3 AND user_id = ?4 AND deleted_at IS NULL)",
                params![now_millis(), id, owner.origin, owner.user_id],
            )?;
            if n == 0 { Err(AppError::InvalidInput("消息不存在或正在生成".into())) } else { Ok(()) }
        })
        .await
    }

    /// 开始一次生成：写入用户消息（`user_text` 为空表示重新生成）和 streaming 状态的助手消息，
    /// 返回发给模型的历史。去掉出错和空的回答，停止生成的部分回答保留（设计文档 7.1）。
    pub async fn chat_begin(&self, owner: Owner, conversation_id: String, user_text: Option<String>, model: String) -> AppResult<ChatBegin> {
        self.run(move |c| {
            let tx = c.transaction()?;
            let system_prompt = check_conv(&tx, &owner, &conversation_id)?;
            let busy: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE conversation_id = ?1 AND status = 'streaming' AND deleted_at IS NULL)",
                params![conversation_id],
                |r| r.get(0),
            )?;
            if busy {
                return Err(AppError::InvalidInput("这个会话正在生成回答".into()));
            }
            let now = now_millis();
            let mut title_changed = false;
            let user_message_id = match &user_text {
                Some(text) => {
                    let has_user: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM messages WHERE conversation_id = ?1 AND role = 'user' AND deleted_at IS NULL)",
                        params![conversation_id],
                        |r| r.get(0),
                    )?;
                    if !has_user {
                        title_changed = tx.execute(
                            "UPDATE conversations SET title = ?1 WHERE id = ?2 AND title = ?3",
                            params![title_from(text), conversation_id, DEFAULT_TITLE],
                        )? > 0;
                    }
                    Some(insert_message(&tx, &conversation_id, "user", &parts_from("", text), None, "complete", now)?)
                }
                None => None,
            };

            let mut history: Vec<ChatMessage> = Vec::new();
            if let Some(p) = system_prompt.filter(|p| !p.trim().is_empty()) {
                history.push(ChatMessage { role: "system".into(), content: p });
            }
            for m in read_messages(&tx, &conversation_id)? {
                let content = text_of(&m.parts);
                let keep = m.role == "user" || (matches!(m.status.as_str(), "complete" | "stopped") && !content.trim().is_empty());
                if keep {
                    history.push(ChatMessage { role: m.role, content });
                }
            }
            if history.last().is_none_or(|m| m.role != "user") {
                return Err(AppError::InvalidInput("没有可以回答的用户消息".into()));
            }

            let assistant_message_id = insert_message(&tx, &conversation_id, "assistant", &[], Some(&model), "streaming", now)?;
            tx.execute(
                "UPDATE conversations SET model_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![model, now, conversation_id],
            )?;
            tx.commit()?;
            Ok(ChatBegin { user_message_id, assistant_message_id, history, title_changed })
        })
        .await
    }

    /// 生成过程中定期保存已收到的内容，异常退出时不至于全丢。已经结束的消息不再改。
    pub async fn msg_progress(&self, id: String, parts: Vec<Part>) -> AppResult<()> {
        self.run(move |c| {
            c.execute(
                "UPDATE messages SET parts = ?1, updated_at = ?2 WHERE id = ?3 AND status = 'streaming'",
                params![serde_json::to_string(&parts).unwrap_or_else(|_| "[]".into()), now_millis(), id],
            )?;
            Ok(())
        })
        .await
    }

    /// 生成结束：写入完整内容和最终状态
    pub async fn msg_finish(&self, id: String, parts: Vec<Part>, status: &'static str, error: Option<MsgError>, usage: Option<Usage>) -> AppResult<()> {
        self.run(move |c| {
            c.execute(
                "UPDATE messages SET parts = ?1, status = ?2, error = ?3, usage_prompt = ?4, usage_completion = ?5, updated_at = ?6
                 WHERE id = ?7",
                params![
                    serde_json::to_string(&parts).unwrap_or_else(|_| "[]".into()),
                    status,
                    error.map(|e| serde_json::to_string(&e).unwrap_or_default()),
                    usage.as_ref().map(|u| u.prompt as i64),
                    usage.as_ref().map(|u| u.completion as i64),
                    now_millis(),
                    id
                ],
            )?;
            Ok(())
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

    fn me(user_id: i64) -> Owner {
        Owner { origin: "https://a.com".into(), user_id }
    }

    async fn reply(db: &Db, id: &str, text: &str, status: &'static str) {
        db.msg_finish(id.into(), parts_from("想", text), status, None, Some(Usage { prompt: 1, completion: 2 })).await.unwrap();
    }

    #[tokio::test]
    async fn conversation_flow_and_history() {
        let db = Db::open_in_memory().unwrap();
        let conv = db.conv_create(me(1), Some("gpt-5".into())).await.unwrap();
        let long = "第一行\n第二行 很长很长很长很长很长很长很长很长很长很长很长很长很长";
        let b = db.chat_begin(me(1), conv.id.clone(), Some(long.into()), "gpt-5".into()).await.unwrap();
        assert!(b.title_changed);
        assert_eq!(b.history, vec![ChatMessage { role: "user".into(), content: long.into() }]);
        // 同一会话正在生成时不能再开始
        assert!(db.chat_begin(me(1), conv.id.clone(), Some("x".into()), "gpt-5".into()).await.is_err());
        reply(&db, &b.assistant_message_id, "答1", "complete").await;

        let list = db.conv_list(me(1), None).await.unwrap();
        assert_eq!(list[0].title, title_from(long));
        assert_eq!(list[0].title.chars().count(), 30);
        assert!(!list[0].title.contains('\n'));

        // 出错的回答不进历史，停止的保留
        let b2 = db.chat_begin(me(1), conv.id.clone(), Some("问2".into()), "claude".into()).await.unwrap();
        assert!(!b2.title_changed);
        db.msg_finish(b2.assistant_message_id.clone(), vec![], "error", Some(MsgError { kind: "network".into(), message: "断了".into() }), None)
            .await
            .unwrap();
        db.msg_delete(me(1), b2.assistant_message_id.clone()).await.unwrap();
        let b3 = db.chat_begin(me(1), conv.id.clone(), None, "claude".into()).await.unwrap();
        let roles: Vec<_> = b3.history.iter().map(|m| (m.role.as_str(), m.content.as_str())).collect();
        assert_eq!(roles, [("user", long), ("assistant", "答1"), ("user", "问2")]);
        reply(&db, &b3.assistant_message_id, "部分", "stopped").await;

        let msgs = db.msg_list(me(1), conv.id.clone()).await.unwrap();
        assert_eq!(msgs.len(), 4);
        assert_eq!(msgs[1].parts, vec![Part::Reasoning { text: "想".into() }, Part::Text { text: "答1".into() }]);
        assert_eq!(msgs[1].usage, Some(Usage { prompt: 1, completion: 2 }));
        assert_eq!(msgs[3].status, "stopped");
        assert_eq!(msgs[3].model_id.as_deref(), Some("claude"));
        assert_eq!(db.conv_list(me(1), None).await.unwrap()[0].model_id.as_deref(), Some("claude"));

        // 重新生成时最后一条不是用户消息
        assert!(db.chat_begin(me(1), conv.id.clone(), None, "claude".into()).await.is_err());
    }

    #[tokio::test]
    async fn accounts_are_isolated() {
        let db = Db::open_in_memory().unwrap();
        let conv = db.conv_create(me(1), None).await.unwrap();
        let b = db.chat_begin(me(1), conv.id.clone(), Some("hi".into()), "m".into()).await.unwrap();
        reply(&db, &b.assistant_message_id, "yo", "complete").await;
        let other = Owner { origin: "https://b.com".into(), user_id: 1 };
        for o in [me(2), other] {
            assert!(db.conv_list(o.clone(), None).await.unwrap().is_empty());
            assert!(db.msg_list(o.clone(), conv.id.clone()).await.is_err());
            assert!(db.conv_rename(o.clone(), conv.id.clone(), "x".into()).await.is_err());
            assert!(db.conv_delete(o.clone(), conv.id.clone()).await.is_err());
            assert!(db.msg_delete(o.clone(), b.assistant_message_id.clone()).await.is_err());
            assert!(db.chat_begin(o, conv.id.clone(), Some("x".into()), "m".into()).await.is_err());
        }
        assert_eq!(db.msg_list(me(1), conv.id.clone()).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn rename_search_delete() {
        let db = Db::open_in_memory().unwrap();
        let a = db.conv_create(me(1), None).await.unwrap();
        let b = db.conv_create(me(1), None).await.unwrap();
        db.conv_rename(me(1), a.id.clone(), "  100%_完成  ".into()).await.unwrap();
        db.conv_rename(me(1), b.id.clone(), "100 完成".into()).await.unwrap();
        assert!(db.conv_rename(me(1), b.id.clone(), "   ".into()).await.is_err());
        let found = db.conv_list(me(1), Some("%_".into())).await.unwrap();
        assert_eq!(found.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["100%_完成"]);
        assert_eq!(db.conv_list(me(1), Some("完成".into())).await.unwrap().len(), 2);
        // 最近改名的在前
        assert_eq!(db.conv_list(me(1), Some(" ".into())).await.unwrap()[0].id, b.id);

        let m = db.chat_begin(me(1), a.id.clone(), Some("hi".into()), "m".into()).await.unwrap();
        // 正在生成的消息不能删
        assert!(db.msg_delete(me(1), m.assistant_message_id.clone()).await.is_err());
        db.conv_delete(me(1), a.id.clone()).await.unwrap();
        assert_eq!(db.conv_list(me(1), None).await.unwrap().len(), 1);
        assert!(db.msg_list(me(1), a.id.clone()).await.is_err());
        let live: i64 = db
            .run(|c| Ok(c.query_row("SELECT COUNT(*) FROM messages WHERE deleted_at IS NULL", [], |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(live, 0);
    }

    #[tokio::test]
    async fn progress_does_not_override_finished() {
        let db = Db::open_in_memory().unwrap();
        let conv = db.conv_create(me(1), None).await.unwrap();
        let b = db.chat_begin(me(1), conv.id.clone(), Some("hi".into()), "m".into()).await.unwrap();
        db.msg_progress(b.assistant_message_id.clone(), parts_from("", "半")).await.unwrap();
        assert_eq!(db.msg_list(me(1), conv.id.clone()).await.unwrap()[1].parts, parts_from("", "半"));
        reply(&db, &b.assistant_message_id, "完整", "complete").await;
        db.msg_progress(b.assistant_message_id.clone(), parts_from("", "半")).await.unwrap();
        assert_eq!(db.msg_list(me(1), conv.id.clone()).await.unwrap()[1].parts, parts_from("想", "完整"));
    }

    #[test]
    fn leftover_streaming_becomes_stopped_on_open() {
        let path = std::env::temp_dir().join(format!("gourdchat-test-{}.db", new_id()));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let db = Db::open(&path).unwrap();
            let conv = db.conv_create(me(1), None).await.unwrap();
            db.chat_begin(me(1), conv.id.clone(), Some("hi".into()), "m".into()).await.unwrap();
            drop(db);
            let db = Db::open(&path).unwrap();
            let msgs = db.msg_list(me(1), conv.id).await.unwrap();
            assert_eq!(msgs[1].status, "stopped");
        });
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}
