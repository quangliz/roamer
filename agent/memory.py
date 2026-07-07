import sqlite3
import sqlite_vec
import json
import numpy as np
import os
from config import DB_PATH

EMBEDDING_MODEL = "text-embedding-3-small"
EMBEDDING_DIM = 1536
DEFAULT_MEMORY_LIMIT = 20

MEMORY_SALIENCE_PATTERNS = [
    "remember",
    "don't forget",
    "for future",
    "next time",
    "my preference",
    "i prefer",
    "i like",
    "i dislike",
    "call me",
    "always",
    "never",
    "when i ask",
    "from now on",
]

def get_connection():
    os.makedirs(os.path.dirname(DB_PATH), exist_ok=True)
    db = sqlite3.connect(DB_PATH)
    try:
        db.enable_load_extension(True)
        sqlite_vec.load(db)
        db.enable_load_extension(False)
    except Exception as e:
        db.close()
        raise RuntimeError(
            "Failed to load the sqlite-vec extension. "
            "Please make sure sqlite-vec is installed correctly in your virtual environment. "
            f"Original error: {e}"
        ) from e
    return db

def init_db():
    db = get_connection()
    # Create metadata table to store actual text contents
    db.execute("""
        CREATE TABLE IF NOT EXISTS memories (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            content TEXT NOT NULL,
            metadata TEXT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP,
            memory_type TEXT DEFAULT 'episodic',
            source TEXT DEFAULT 'agent',
            deleted_at DATETIME
        )
    """)
    _ensure_column(db, "memories", "memory_type", "TEXT DEFAULT 'episodic'")
    _ensure_column(db, "memories", "source", "TEXT DEFAULT 'agent'")
    _ensure_column(db, "memories", "deleted_at", "DATETIME")
    # Create sqlite-vec virtual table for similarity search
    # vec0 virtual tables require rowid matching the primary key of our metadata table
    try:
        db.execute(f"CREATE VIRTUAL TABLE vec_memories USING vec0(embedding float[{EMBEDDING_DIM}])")
    except sqlite3.OperationalError:
        # Table already exists
        pass
    db.commit()
    db.close()


def _ensure_column(db, table, column, definition):
    columns = {row[1] for row in db.execute(f"PRAGMA table_info({table})")}
    if column not in columns:
        db.execute(f"ALTER TABLE {table} ADD COLUMN {column} {definition}")


def get_embedding(client, text):
    response = client.embeddings.create(
        model=EMBEDDING_MODEL,
        input=[text]
    )
    return response.data[0].embedding

def _metadata_value(metadata, key, default=None):
    if not isinstance(metadata, dict):
        return default
    value = metadata.get(key, default)
    return str(value) if value is not None else default


def add_memory(client, content, metadata=None):
    db = get_connection()
    try:
        # 1. Generate embedding
        emb = get_embedding(client, content)
        
        # 2. Insert text content
        cursor = db.cursor()
        metadata = metadata or {}
        memory_type = _metadata_value(metadata, "type", "episodic")
        source = _metadata_value(metadata, "source", "agent")
        meta_str = json.dumps(metadata) if metadata else None
        cursor.execute(
            "INSERT INTO memories (content, metadata, memory_type, source) VALUES (?, ?, ?, ?)",
            (content, meta_str, memory_type, source)
        )
        rowid = cursor.lastrowid
        
        # 3. Insert embedding with the same rowid
        # Convert list of floats to binary for sqlite-vec efficiency
        emb_blob = sqlite_vec.serialize_float32(emb)
        cursor.execute(
            "INSERT INTO vec_memories (rowid, embedding) VALUES (?, ?)",
            (rowid, emb_blob)
        )
        db.commit()
        return rowid
    finally:
        db.close()

def query_memory(client, query_text, limit=3):
    db = get_connection()
    try:
        emb = get_embedding(client, query_text)
        emb_blob = sqlite_vec.serialize_float32(emb)
        
        # Query using vec_distance_cosine
        cursor = db.cursor()
        results = cursor.execute("""
            SELECT 
                m.id,
                m.content, 
                m.metadata, 
                m.timestamp,
                m.memory_type,
                m.source,
                vec_distance_cosine(v.embedding, ?) as distance
            FROM vec_memories v
            JOIN memories m ON v.rowid = m.id
            WHERE m.deleted_at IS NULL
            ORDER BY distance ASC
            LIMIT ?
        """, (emb_blob, limit)).fetchall()
        
        memories = []
        for memory_id, content, metadata, timestamp, memory_type, source, distance in results:
            # Distance <= 0.5 is usually a decent match for cosine distance (1 - cosine_similarity)
            memories.append({
                "id": memory_id,
                "content": content,
                "metadata": json.loads(metadata) if metadata else {},
                "timestamp": timestamp,
                "memory_type": memory_type,
                "source": source,
                "distance": distance
            })
        return memories
    finally:
        db.close()


def list_memories(limit=DEFAULT_MEMORY_LIMIT, memory_type=None, include_deleted=False):
    db = get_connection()
    try:
        clauses = []
        params = []
        if not include_deleted:
            clauses.append("deleted_at IS NULL")
        if memory_type:
            clauses.append("memory_type = ?")
            params.append(memory_type)
        where = f"WHERE {' AND '.join(clauses)}" if clauses else ""
        params.append(int(limit) if int(limit) > 0 else DEFAULT_MEMORY_LIMIT)
        rows = db.execute(
            f"""
            SELECT id, content, metadata, timestamp, memory_type, source, deleted_at
            FROM memories
            {where}
            ORDER BY timestamp DESC, id DESC
            LIMIT ?
            """,
            params,
        ).fetchall()
        return [
            {
                "id": memory_id,
                "content": content,
                "metadata": json.loads(metadata) if metadata else {},
                "timestamp": timestamp,
                "memory_type": memory_type,
                "source": source,
                "deleted_at": deleted_at,
            }
            for memory_id, content, metadata, timestamp, memory_type, source, deleted_at in rows
        ]
    finally:
        db.close()


def forget_memory(memory_id):
    db = get_connection()
    try:
        cursor = db.cursor()
        cursor.execute(
            "UPDATE memories SET deleted_at = CURRENT_TIMESTAMP WHERE id = ? AND deleted_at IS NULL",
            (int(memory_id),),
        )
        deleted = cursor.rowcount > 0
        if deleted:
            try:
                cursor.execute("DELETE FROM vec_memories WHERE rowid = ?", (int(memory_id),))
            except sqlite3.OperationalError:
                pass
        db.commit()
        return deleted
    finally:
        db.close()


def should_store_memory(query, response, policy="salient"):
    policy = (policy or "salient").strip().lower()
    if policy in {"off", "false", "none", "disabled"}:
        return False, "disabled_by_policy"
    if policy in {"all", "always"}:
        return True, "all_turns_policy"
    if policy in {"manual", "manual_only"}:
        return False, "manual_only_policy"

    combined = f"{query}\n{response}".lower()
    for pattern in MEMORY_SALIENCE_PATTERNS:
        if pattern in combined:
            return True, f"matched_salience_pattern:{pattern}"
    return False, "not_salient"


def format_memory_list(memories):
    if not memories:
        return "No memories found."
    lines = []
    for memory in memories:
        content = memory["content"].replace("\n", " ").strip()
        if len(content) > 240:
            content = content[:237] + "..."
        lines.append(
            f"[{memory['id']}] {memory['timestamp']} "
            f"({memory.get('memory_type') or 'memory'}, {memory.get('source') or 'unknown'}): {content}"
        )
    return "\n".join(lines)
