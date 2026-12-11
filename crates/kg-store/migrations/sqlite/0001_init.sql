-- Graph items keep their full JSON in `body` (source of truth, evolves with the domain model);
-- the other columns are denormalized for querying and indexing. Timestamps are ISO-8601 UTC text
-- (`YYYY-MM-DDTHH:MM:SSZ`), which sorts chronologically.

CREATE TABLE projects (
    name        TEXT PRIMARY KEY,
    root        TEXT,
    schema_json TEXT NOT NULL,
    revision    INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL
);

CREATE TABLE nodes (
    project        TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    id             TEXT NOT NULL,
    type           TEXT NOT NULL,
    title          TEXT NOT NULL,
    summary        TEXT NOT NULL,
    domain         TEXT,
    status         TEXT NOT NULL,
    level          INTEGER NOT NULL,
    next_review_at TEXT NOT NULL,
    created_at     TEXT NOT NULL,
    created_by     TEXT NOT NULL,
    updated_at     TEXT,
    body           TEXT NOT NULL,
    PRIMARY KEY (project, id)
);
CREATE INDEX nodes_by_status ON nodes(project, status, next_review_at);
CREATE INDEX nodes_by_type ON nodes(project, type);
CREATE INDEX nodes_by_domain ON nodes(project, domain);

CREATE TABLE edges (
    project        TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    id             TEXT NOT NULL,
    from_id        TEXT NOT NULL,
    type           TEXT NOT NULL,
    to_id          TEXT NOT NULL,
    status         TEXT NOT NULL,
    next_review_at TEXT NOT NULL,
    body           TEXT NOT NULL,
    PRIMARY KEY (project, id)
);
CREATE INDEX edges_by_from ON edges(project, from_id);
CREATE INDEX edges_by_to ON edges(project, to_id);

-- Which items cite which file/URL (answers "what do we know about this file?").
CREATE TABLE item_sources (
    project   TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    item_id   TEXT NOT NULL,
    nature    TEXT NOT NULL,
    kind      TEXT NOT NULL,
    repo      TEXT,
    path      TEXT,
    url       TEXT,
    reference TEXT
);
CREATE INDEX item_sources_by_item ON item_sources(project, item_id);
CREATE INDEX item_sources_by_path ON item_sources(project, repo, path);

CREATE TABLE tasks (
    project   TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    id        TEXT NOT NULL,
    state     TEXT NOT NULL,
    opened_at TEXT NOT NULL,
    body      TEXT NOT NULL,
    PRIMARY KEY (project, id)
);

CREATE TABLE journal (
    seq       INTEGER PRIMARY KEY AUTOINCREMENT,
    project   TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    at        TEXT NOT NULL,
    operation TEXT NOT NULL,
    item_id   TEXT NOT NULL,
    nature    TEXT NOT NULL,
    agent     TEXT,
    session   TEXT,
    task      TEXT,
    body      TEXT NOT NULL
);
CREATE INDEX journal_by_project ON journal(project, at);

CREATE TABLE sessions (
    seq     INTEGER PRIMARY KEY AUTOINCREMENT,
    project TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    at      TEXT NOT NULL,
    author  TEXT,
    host    TEXT,
    session TEXT,
    body    TEXT NOT NULL
);

-- Canvases, Changes, specs and other documents not modelled relationally yet.
CREATE TABLE documents (
    project      TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    kind         TEXT NOT NULL,
    id           TEXT NOT NULL,
    content_type TEXT NOT NULL,
    body         TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    PRIMARY KEY (project, kind, id)
);
