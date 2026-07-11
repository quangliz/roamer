use std::cmp::Ordering;
use std::path::PathBuf;

use anyhow::{Result, anyhow};
use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::openai::OpenAiTransport;
use crate::paths::RuntimePaths;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub id: i64,
    pub content: String,
    pub metadata: Value,
    pub timestamp: String,
    pub memory_type: String,
    pub source: String,
    pub deleted_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similarity: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct MemoryStore {
    path: PathBuf,
}

pub struct NewMemory<'a> {
    pub content: &'a str,
    pub metadata: Value,
    pub memory_type: &'a str,
    pub source: &'a str,
}

impl MemoryStore {
    pub fn new(paths: &RuntimePaths) -> Self {
        Self {
            path: paths.memory_db.clone(),
        }
    }

    pub fn init(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(&self.path)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS memories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                content TEXT NOT NULL,
                metadata TEXT,
                timestamp DATETIME DEFAULT CURRENT_TIMESTAMP,
                memory_type TEXT DEFAULT 'episodic',
                source TEXT DEFAULT 'agent',
                deleted_at DATETIME
            );
            CREATE TABLE IF NOT EXISTS memory_embeddings (
                memory_id INTEGER PRIMARY KEY,
                model TEXT NOT NULL,
                dimensions INTEGER NOT NULL,
                embedding BLOB NOT NULL,
                embedded_at TEXT NOT NULL,
                FOREIGN KEY(memory_id) REFERENCES memories(id)
            );",
        )?;
        ensure_column(
            &connection,
            "memories",
            "memory_type",
            "TEXT DEFAULT 'episodic'",
        )?;
        ensure_column(&connection, "memories", "source", "TEXT DEFAULT 'agent'")?;
        ensure_column(&connection, "memories", "deleted_at", "DATETIME")?;
        Ok(())
    }

    pub fn list(&self, limit: usize, include_deleted: bool) -> Result<Vec<Memory>> {
        self.init()?;
        let connection = Connection::open(&self.path)?;
        let sql = if include_deleted {
            "SELECT id, content, metadata, timestamp, memory_type, source, deleted_at FROM memories ORDER BY timestamp DESC, id DESC LIMIT ?1"
        } else {
            "SELECT id, content, metadata, timestamp, memory_type, source, deleted_at FROM memories WHERE deleted_at IS NULL ORDER BY timestamp DESC, id DESC LIMIT ?1"
        };
        let mut statement = connection.prepare(sql)?;
        let rows = statement.query_map([limit.max(1) as i64], row_to_memory)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn forget(&self, id: i64) -> Result<bool> {
        self.init()?;
        let connection = Connection::open(&self.path)?;
        let changed = connection.execute(
            "UPDATE memories SET deleted_at = CURRENT_TIMESTAMP WHERE id = ?1 AND deleted_at IS NULL",
            [id],
        )?;
        Ok(changed > 0)
    }

    pub async fn add(
        &self,
        transport: &dyn OpenAiTransport,
        model: &str,
        dimensions: usize,
        memory: NewMemory<'_>,
    ) -> Result<(i64, bool)> {
        self.init()?;
        let connection = Connection::open(&self.path)?;
        connection.execute(
            "INSERT INTO memories (content, metadata, memory_type, source) VALUES (?1, ?2, ?3, ?4)",
            params![
                memory.content,
                memory.metadata.to_string(),
                memory.memory_type,
                memory.source
            ],
        )?;
        let id = connection.last_insert_rowid();
        drop(connection);
        let embedded = match transport
            .embeddings(model, dimensions, &[memory.content.to_string()])
            .await
        {
            Ok(vectors) if vectors.len() == 1 => {
                self.store_embedding(id, model, &vectors[0])?;
                true
            }
            _ => false,
        };
        Ok((id, embedded))
    }

    pub async fn search(
        &self,
        transport: &dyn OpenAiTransport,
        model: &str,
        dimensions: usize,
        query: &str,
        limit: usize,
        lazy_batch: usize,
    ) -> Result<Vec<Memory>> {
        self.init()?;
        let query_vector = match transport
            .embeddings(model, dimensions, &[query.to_string()])
            .await
        {
            Ok(mut vectors) if vectors.len() == 1 => vectors.remove(0),
            _ => return self.list(limit, false),
        };

        let missing = self.missing_embeddings(model, dimensions, lazy_batch)?;
        if !missing.is_empty() {
            let inputs = missing
                .iter()
                .map(|(_, content)| content.clone())
                .collect::<Vec<_>>();
            if let Ok(vectors) = transport.embeddings(model, dimensions, &inputs).await {
                for ((id, _), vector) in missing.into_iter().zip(vectors) {
                    self.store_embedding(id, model, &vector)?;
                }
            }
        }

        let connection = Connection::open(&self.path)?;
        let mut statement = connection.prepare(
            "SELECT m.id, m.content, m.metadata, m.timestamp, m.memory_type, m.source, m.deleted_at, e.embedding
             FROM memories m JOIN memory_embeddings e ON e.memory_id = m.id
             WHERE m.deleted_at IS NULL AND e.model = ?1 AND e.dimensions = ?2"
        )?;
        let rows = statement.query_map(params![model, dimensions as i64], |row| {
            let memory = row_to_memory(row)?;
            let blob: Vec<u8> = row.get(7)?;
            Ok((memory, decode_vector(&blob)))
        })?;
        let mut ranked = Vec::new();
        for row in rows {
            let (mut memory, vector) = row?;
            if let Ok(vector) = vector
                && let Some(similarity) = cosine_similarity(&query_vector, &vector)
            {
                memory.similarity = Some(similarity);
                ranked.push(memory);
            }
        }
        ranked.sort_by(|left, right| {
            right
                .similarity
                .partial_cmp(&left.similarity)
                .unwrap_or(Ordering::Equal)
        });
        ranked.truncate(limit.max(1));
        if ranked.is_empty() {
            self.list(limit, false)
        } else {
            Ok(ranked)
        }
    }

    pub async fn reindex(
        &self,
        transport: &dyn OpenAiTransport,
        model: &str,
        dimensions: usize,
        batch_size: usize,
    ) -> Result<usize> {
        self.init()?;
        let mut total = 0;
        loop {
            let missing = self.missing_embeddings(model, dimensions, batch_size)?;
            if missing.is_empty() {
                break;
            }
            let inputs = missing
                .iter()
                .map(|(_, content)| content.clone())
                .collect::<Vec<_>>();
            let vectors = transport.embeddings(model, dimensions, &inputs).await?;
            if vectors.len() != missing.len() {
                return Err(anyhow!("embedding batch count mismatch"));
            }
            for ((id, _), vector) in missing.into_iter().zip(vectors) {
                self.store_embedding(id, model, &vector)?;
                total += 1;
            }
        }
        Ok(total)
    }

    fn missing_embeddings(
        &self,
        model: &str,
        dimensions: usize,
        limit: usize,
    ) -> Result<Vec<(i64, String)>> {
        let connection = Connection::open(&self.path)?;
        let mut statement = connection.prepare(
            "SELECT m.id, m.content FROM memories m
             LEFT JOIN memory_embeddings e ON e.memory_id = m.id AND e.model = ?1 AND e.dimensions = ?2
             WHERE m.deleted_at IS NULL AND e.memory_id IS NULL
             ORDER BY m.id ASC LIMIT ?3"
        )?;
        let rows = statement.query_map(
            params![model, dimensions as i64, limit.max(1) as i64],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    fn store_embedding(&self, id: i64, model: &str, vector: &[f32]) -> Result<()> {
        if vector.is_empty() || vector.iter().any(|value| !value.is_finite()) {
            return Err(anyhow!("refusing to store invalid embedding"));
        }
        let connection = Connection::open(&self.path)?;
        connection.execute(
            "INSERT INTO memory_embeddings (memory_id, model, dimensions, embedding, embedded_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(memory_id) DO UPDATE SET model=excluded.model, dimensions=excluded.dimensions, embedding=excluded.embedding, embedded_at=excluded.embedded_at",
            params![id, model, vector.len() as i64, encode_vector(vector), Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)],
        )?;
        Ok(())
    }
}

pub fn should_store(query: &str, response: &str, policy: &str) -> bool {
    match policy.trim().to_ascii_lowercase().as_str() {
        "off" | "false" | "none" | "disabled" | "manual" | "manual_only" => false,
        "all" | "always" => true,
        _ => {
            let combined = format!("{query}\n{response}").to_ascii_lowercase();
            [
                "remember",
                "don't forget",
                "for future",
                "next time",
                "my preference",
                "i prefer",
                "call me",
                "from now on",
            ]
            .iter()
            .any(|pattern| combined.contains(pattern))
        }
    }
}

pub fn format_list(memories: &[Memory]) -> String {
    if memories.is_empty() {
        return "No memories found.".to_string();
    }
    memories
        .iter()
        .map(|memory| {
            let mut content = memory.content.replace('\n', " ");
            if content.chars().count() > 240 {
                content = content.chars().take(237).collect::<String>() + "...";
            }
            let score = memory
                .similarity
                .map(|value| format!(", similarity={value:.3}"))
                .unwrap_or_default();
            format!(
                "[{}] {} ({}, {}{}): {}",
                memory.id, memory.timestamp, memory.memory_type, memory.source, score, content
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn row_to_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<Memory> {
    let metadata: Option<String> = row.get(2)?;
    Ok(Memory {
        id: row.get(0)?,
        content: row.get(1)?,
        metadata: metadata
            .and_then(|value| serde_json::from_str(&value).ok())
            .unwrap_or(Value::Object(Default::default())),
        timestamp: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
        memory_type: row
            .get::<_, Option<String>>(4)?
            .unwrap_or_else(|| "episodic".to_string()),
        source: row
            .get::<_, Option<String>>(5)?
            .unwrap_or_else(|| "agent".to_string()),
        deleted_at: row.get(6)?,
        similarity: None,
    })
}

fn ensure_column(
    connection: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<()> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})"))?;
    let columns = statement
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if !columns.iter().any(|name| name == column) {
        connection.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
            [],
        )?;
    }
    Ok(())
}

fn encode_vector(vector: &[f32]) -> Vec<u8> {
    vector
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn decode_vector(blob: &[u8]) -> Result<Vec<f32>> {
    if !blob.len().is_multiple_of(4) {
        return Err(anyhow!("embedding BLOB length is not divisible by four"));
    }
    Ok(blob
        .chunks_exact(4)
        .map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap()))
        .collect())
}

fn cosine_similarity(left: &[f32], right: &[f32]) -> Option<f32> {
    if left.len() != right.len() || left.is_empty() {
        return None;
    }
    let (mut dot, mut left_norm, mut right_norm) = (0.0f64, 0.0f64, 0.0f64);
    for (&left, &right) in left.iter().zip(right) {
        dot += left as f64 * right as f64;
        left_norm += (left as f64).powi(2);
        right_norm += (right as f64).powi(2);
    }
    if left_norm == 0.0 || right_norm == 0.0 {
        return None;
    }
    Some((dot / (left_norm.sqrt() * right_norm.sqrt())) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use tempfile::tempdir;
    use tokio::sync::mpsc;

    struct FakeEmbeddings {
        fail: bool,
    }

    #[async_trait]
    impl OpenAiTransport for FakeEmbeddings {
        async fn stream_response(
            &self,
            _: Value,
            _: mpsc::UnboundedSender<crate::openai::StreamUpdate>,
        ) -> Result<crate::openai::ResponseTurn> {
            unreachable!()
        }
        async fn embeddings(
            &self,
            _: &str,
            dimensions: usize,
            inputs: &[String],
        ) -> Result<Vec<Vec<f32>>> {
            if self.fail {
                return Err(anyhow!("offline"));
            }
            Ok(inputs
                .iter()
                .map(|input| {
                    let mut vector = vec![0.0; dimensions];
                    vector[if input.contains("rust") {
                        0
                    } else {
                        1.min(dimensions - 1)
                    }] = 1.0;
                    vector
                })
                .collect())
        }
    }

    #[tokio::test]
    async fn reindexes_orders_soft_deletes_and_preserves_legacy_table() {
        let dir = tempdir().unwrap();
        let paths = RuntimePaths::from_home(dir.path());
        let connection = Connection::open(&paths.memory_db).unwrap();
        connection.execute_batch("CREATE TABLE memories (id INTEGER PRIMARY KEY, content TEXT, metadata TEXT, timestamp TEXT DEFAULT CURRENT_TIMESTAMP); CREATE TABLE vec_memories (rowid INTEGER, embedding BLOB);").unwrap();
        connection
            .execute(
                "INSERT INTO memories(content) VALUES ('rust ownership'), ('flower garden')",
                [],
            )
            .unwrap();
        drop(connection);
        let store = MemoryStore::new(&paths);
        let transport = FakeEmbeddings { fail: false };
        assert_eq!(store.reindex(&transport, "model-a", 2, 1).await.unwrap(), 2);
        assert_eq!(store.reindex(&transport, "model-a", 2, 4).await.unwrap(), 0);
        let results = store
            .search(&transport, "model-a", 2, "rust help", 2, 4)
            .await
            .unwrap();
        assert_eq!(results[0].content, "rust ownership");
        assert_eq!(store.reindex(&transport, "model-b", 3, 4).await.unwrap(), 2);
        let connection = Connection::open(&paths.memory_db).unwrap();
        let model: String = connection
            .query_row(
                "SELECT model FROM memory_embeddings WHERE memory_id = ?1",
                [results[0].id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(model, "model-b");
        drop(connection);
        assert!(store.forget(results[0].id).unwrap());
        assert!(
            store
                .list(10, false)
                .unwrap()
                .iter()
                .all(|memory| memory.content != "rust ownership")
        );
        let connection = Connection::open(&paths.memory_db).unwrap();
        let exists: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='vec_memories'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(exists, 1);
    }

    #[tokio::test]
    async fn embedding_failure_falls_back_to_recent_text_memories() {
        let dir = tempdir().unwrap();
        let paths = RuntimePaths::from_home(dir.path());
        let store = MemoryStore::new(&paths);
        store.init().unwrap();
        let connection = Connection::open(&paths.memory_db).unwrap();
        connection.execute("INSERT INTO memories(content, memory_type, source) VALUES ('recent note', 'semantic', 'test')", []).unwrap();
        drop(connection);
        let results = store
            .search(&FakeEmbeddings { fail: true }, "model", 2, "anything", 3, 3)
            .await
            .unwrap();
        assert_eq!(results[0].content, "recent note");
        assert_eq!(results[0].similarity, None);
    }

    #[tokio::test]
    async fn creates_text_first_and_stores_a_rust_embedding_when_available() {
        let dir = tempdir().unwrap();
        let paths = RuntimePaths::from_home(dir.path());
        let store = MemoryStore::new(&paths);
        let (id, embedded) = store
            .add(
                &FakeEmbeddings { fail: false },
                "model",
                2,
                NewMemory {
                    content: "remember rust",
                    metadata: Value::Object(Default::default()),
                    memory_type: "semantic",
                    source: "test",
                },
            )
            .await
            .unwrap();
        assert!(embedded);
        assert_eq!(store.list(10, false).unwrap()[0].id, id);
        let connection = Connection::open(&paths.memory_db).unwrap();
        let dimensions: i64 = connection
            .query_row(
                "SELECT dimensions FROM memory_embeddings WHERE memory_id = ?1",
                [id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(dimensions, 2);
    }
}
