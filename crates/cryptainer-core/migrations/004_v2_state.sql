-- A row exists only while a writing job runs. One left at startup means it was interrupted.
CREATE TABLE jobs (
    id         TEXT PRIMARY KEY NOT NULL,
    kind       TEXT NOT NULL,
    name       TEXT NOT NULL,
    started_at TEXT NOT NULL
);
-- Speeds measured on this device, used for time estimates.
CREATE TABLE measurements (
    key   TEXT PRIMARY KEY NOT NULL,
    value REAL NOT NULL
);
