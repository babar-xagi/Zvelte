"""Create a new ledger with deterministic demo data. Never replace an existing DB."""
from pathlib import Path
import sqlite3
import sys

def initialize(path):
    path = Path(path)
    path.touch(mode=0o600, exist_ok=False)
    db = sqlite3.connect(path)
    try:
        db.executescript(Path(__file__).with_name("schema.sql").read_text())
        with db:
            db.executemany("INSERT INTO customers VALUES(?,?)", ((i, f"Customer {i}") for i in range(1, 1001)))
            db.executemany("INSERT INTO products VALUES(?,?)", ((i, 100 + i*7) for i in range(1, 101)))
            db.executemany("INSERT INTO orders VALUES('demo',?,?,?,1)",
                           ((i, i % 1000 + 1, "paid" if i % 3 == 0 else "open") for i in range(1, 10001)))
            db.executemany("INSERT INTO items VALUES('demo',?,?,?,?)",
                           ((i, sku, sku, 100 + sku*7) for i in range(1, 10001) for sku in (1,2,3)))
        db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    finally:
        db.close()

if __name__ == "__main__":
    initialize(sys.argv[1] if len(sys.argv) > 1 else "orders.sqlite")
