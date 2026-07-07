#!/usr/bin/env python3
import os
import sys
import tempfile

ROOT_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT_DIR)
sys.path.insert(0, os.path.join(ROOT_DIR, "agent"))

import sqlite3
if not hasattr(sqlite3.Connection, "enable_load_extension"):
    print("memory lifecycle checks skipped: sqlite3 does not support enable_load_extension")
    raise SystemExit(0)

try:
    import memory
except ModuleNotFoundError as e:
    if e.name == "sqlite_vec":
        print("memory lifecycle checks skipped: sqlite_vec is not installed for this Python")
        raise SystemExit(0)
    raise


class FakeEmbeddingResponse:
    def __init__(self):
        self.data = [type("EmbeddingData", (), {"embedding": [1.0] + [0.0] * (memory.EMBEDDING_DIM - 1)})()]


class FakeEmbeddings:
    def create(self, model, input):
        return FakeEmbeddingResponse()


class FakeClient:
    embeddings = FakeEmbeddings()


def main():
    with tempfile.TemporaryDirectory() as tmp:
        memory.DB_PATH = os.path.join(tmp, "memory.db")
        client = FakeClient()

        memory.init_db()
        semantic_id = memory.add_memory(
            client,
            "User prefers concise answers in Vietnamese.",
            {"type": "semantic", "source": "test"},
        )
        episodic_id = memory.add_memory(
            client,
            "User debugged Roamer harness memory lifecycle.",
            {"type": "episodic", "source": "test"},
        )

        recent = memory.list_memories(limit=10)
        assert {item["id"] for item in recent} == {semantic_id, episodic_id}
        assert any(item["memory_type"] == "semantic" for item in recent)

        queried = memory.query_memory(client, "Vietnamese answer preference", limit=2)
        assert queried
        assert "id" in queried[0]
        assert "memory_type" in queried[0]

        assert memory.forget_memory(semantic_id)
        assert not memory.forget_memory(semantic_id)
        remaining = memory.list_memories(limit=10)
        assert {item["id"] for item in remaining} == {episodic_id}

        include_deleted = memory.list_memories(limit=10, include_deleted=True)
        assert {item["id"] for item in include_deleted} == {semantic_id, episodic_id}
        assert any(item["id"] == semantic_id and item["deleted_at"] for item in include_deleted)

        should_store, reason = memory.should_store_memory(
            "Please remember that I prefer short replies.",
            "Got it.",
            "salient",
        )
        assert should_store and reason.startswith("matched_salience_pattern")
        should_store, reason = memory.should_store_memory("What time is it?", "It is noon.", "salient")
        assert not should_store and reason == "not_salient"
        should_store, reason = memory.should_store_memory("Anything", "Anything", "manual_only")
        assert not should_store and reason == "manual_only_policy"

    print("memory lifecycle checks passed")


if __name__ == "__main__":
    main()
