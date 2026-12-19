PRAGMA journal_mode=WAL;
PRAGMA synchronous=FULL;
PRAGMA foreign_keys=ON;
CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE products(id INTEGER PRIMARY KEY, price INTEGER NOT NULL CHECK(price>0));
CREATE TABLE orders(
 owner TEXT NOT NULL, id INTEGER NOT NULL, customer INTEGER NOT NULL REFERENCES customers(id),
 status TEXT NOT NULL CHECK(status IN ('open','paid','cancelled')),
 version INTEGER NOT NULL CHECK(version>0), PRIMARY KEY(owner,id)
) WITHOUT ROWID;
CREATE INDEX by_status ON orders(owner,status,id DESC);
CREATE TABLE items(
 owner TEXT NOT NULL, oid INTEGER NOT NULL, sku INTEGER NOT NULL REFERENCES products(id),
 qty INTEGER NOT NULL CHECK(qty BETWEEN 1 AND 100), price INTEGER NOT NULL,
 PRIMARY KEY(owner,oid,sku), FOREIGN KEY(owner,oid) REFERENCES orders(owner,id) ON DELETE CASCADE
) WITHOUT ROWID;
CREATE TABLE audit(
 seq INTEGER PRIMARY KEY, owner TEXT NOT NULL, oid INTEGER NOT NULL,
 action TEXT NOT NULL, version INTEGER NOT NULL, created INTEGER NOT NULL DEFAULT(unixepoch())
);
CREATE INDEX by_order ON audit(owner,oid,seq);
