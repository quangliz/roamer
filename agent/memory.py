import sqlite3
import sqlite_vec
import json
import numpy as np
from config import DB_PATH

EMBEDDING_MODEL = "text-embedding-3-small"
EMBEDDING_DIM = 1536

def get_connection():
    db = sqlite3.connect(DB_PATH)
    db.enable_load_extension(True)
    sqlite_vec.load(db)
    db.enable_load_extension(False)
    return db

def init_db():
    db = get_connection()
    # Create metadata table to store actual text contents
    db.execute("""
        CREATE TABLE IF NOT EXISTS memories (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            content TEXT NOT NULL,
            metadata TEXT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP
        )
    """)
    # Create sqlite-vec virtual table for similarity search
    # vec0 virtual tables require rowid matching the primary key of our metadata table
    try:
        db.execute(f"CREATE VIRTUAL TABLE vec_memories USING vec0(embedding float[{EMBEDDING_DIM}])")
    except sqlite3.OperationalError:
        # Table already exists
        pass
    db.commit()
    db.close()

def get_embedding(client, text):
    response = client.embeddings.create(
        model=EMBEDDING_MODEL,
        input=[text]
    )
    return response.data[0].embedding

def add_memory(client, content, metadata=None):
    db = get_connection()
    try:
        # 1. Generate embedding
        emb = get_embedding(client, content)
        
        # 2. Insert text content
        cursor = db.cursor()
        meta_str = json.dumps(metadata) if metadata else None
        cursor.execute(
            "INSERT INTO memories (content, metadata) VALUES (?, ?)",
            (content, meta_str)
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
                m.content, 
                m.metadata, 
                m.timestamp,
                vec_distance_cosine(v.embedding, ?) as distance
            FROM vec_memories v
            JOIN memories m ON v.rowid = m.id
            ORDER BY distance ASC
            LIMIT ?
        """, (emb_blob, limit)).fetchall()
        
        memories = []
        for content, metadata, timestamp, distance in results:
            # Distance <= 0.5 is usually a decent match for cosine distance (1 - cosine_similarity)
            memories.append({
                "content": content,
                "metadata": json.loads(metadata) if metadata else {},
                "timestamp": timestamp,
                "distance": distance
            })
        return memories
    finally:
        db.close()
