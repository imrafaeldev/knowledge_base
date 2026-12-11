-- Local telemetry of how the graph is used. Kept apart from the graph on purpose: reading and
-- rating never change the revision of a project. `usage_counts` aggregates by day; `subject` is
-- an item id (kind 'item') or a search term nobody answered (kind 'gap').
CREATE TABLE usage_counts (
    project TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    day     TEXT NOT NULL,
    kind    TEXT NOT NULL,
    subject TEXT NOT NULL,
    event   TEXT NOT NULL,
    n       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (project, day, kind, subject, event)
);

-- What each agent session has read, so that a later write citing it counts as use.
CREATE TABLE usage_session_reads (
    project TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    session TEXT NOT NULL,
    item_id TEXT NOT NULL,
    day     TEXT NOT NULL,
    PRIMARY KEY (project, session, item_id)
);

-- Ratings of an item: useful, useless or misleading, with the reason.
CREATE TABLE usage_ratings (
    seq     INTEGER PRIMARY KEY AUTOINCREMENT,
    project TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    at      TEXT NOT NULL,
    item_id TEXT NOT NULL,
    body    TEXT NOT NULL
);
CREATE INDEX usage_ratings_by_item ON usage_ratings(project, item_id);
