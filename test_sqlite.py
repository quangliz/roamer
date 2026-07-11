import sqlite3
import sqlite_vec

db = sqlite3.connect(':memory:')
db.enable_load_extension(True)
sqlite_vec.load(db)
print("Success")
