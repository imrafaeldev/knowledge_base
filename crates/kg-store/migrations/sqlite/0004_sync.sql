CREATE TABLE IF NOT EXISTS sync_state (
    project TEXT PRIMARY KEY REFERENCES projects(name) ON DELETE CASCADE,
    position BIGINT NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS sync_events (
    project TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    position BIGINT NOT NULL, entity TEXT NOT NULL, item_id TEXT NOT NULL,
    body TEXT, created BIGINT NOT NULL, PRIMARY KEY(project, position)
);
CREATE TABLE IF NOT EXISTS sync_operations (
    project TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    id TEXT NOT NULL, digest TEXT NOT NULL, revision BIGINT NOT NULL,
    created BIGINT NOT NULL, PRIMARY KEY(project, id)
);
CREATE TABLE IF NOT EXISTS sync_devices (
    project TEXT NOT NULL REFERENCES projects(name) ON DELETE CASCADE,
    id TEXT NOT NULL, position BIGINT NOT NULL, seen BIGINT NOT NULL, PRIMARY KEY(project,id)
);
CREATE INDEX IF NOT EXISTS sync_expiry ON sync_events(project,created);
CREATE INDEX IF NOT EXISTS operation_expiry ON sync_operations(project,created);
CREATE TRIGGER IF NOT EXISTS kg_sync_nodes_insert AFTER INSERT ON nodes
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'nodes',NEW.id,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_nodes_update AFTER UPDATE ON nodes
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'nodes',NEW.id,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_nodes_delete AFTER DELETE ON nodes
WHEN EXISTS (SELECT 1 FROM projects WHERE name=OLD.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (OLD.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'nodes',OLD.id,NULL,unixepoch() FROM sync_state WHERE project=OLD.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_edges_insert AFTER INSERT ON edges
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'edges',NEW.id,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_edges_update AFTER UPDATE ON edges
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'edges',NEW.id,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_edges_delete AFTER DELETE ON edges
WHEN EXISTS (SELECT 1 FROM projects WHERE name=OLD.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (OLD.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'edges',OLD.id,NULL,unixepoch() FROM sync_state WHERE project=OLD.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_tasks_insert AFTER INSERT ON tasks
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'tasks',NEW.id,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_tasks_update AFTER UPDATE ON tasks
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'tasks',NEW.id,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_tasks_delete AFTER DELETE ON tasks
WHEN EXISTS (SELECT 1 FROM projects WHERE name=OLD.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (OLD.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'tasks',OLD.id,NULL,unixepoch() FROM sync_state WHERE project=OLD.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_documents_insert AFTER INSERT ON documents
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,NEW.kind,NEW.id,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_documents_update AFTER UPDATE ON documents
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,NEW.kind,NEW.id,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_documents_delete AFTER DELETE ON documents
WHEN EXISTS (SELECT 1 FROM projects WHERE name=OLD.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (OLD.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,OLD.kind,OLD.id,NULL,unixepoch() FROM sync_state WHERE project=OLD.project;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_projects_update AFTER UPDATE OF schema_json ON projects
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.name)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.name,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'projects',NEW.name,NEW.schema_json,unixepoch() FROM sync_state WHERE project=NEW.name;
END;
CREATE TRIGGER IF NOT EXISTS kg_sync_journal_insert AFTER INSERT ON journal
WHEN EXISTS (SELECT 1 FROM projects WHERE name=NEW.project)
BEGIN
    INSERT INTO sync_state(project,position) VALUES (NEW.project,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    SELECT project,position,'journal',NEW.seq,NEW.body,unixepoch() FROM sync_state WHERE project=NEW.project;
END;
