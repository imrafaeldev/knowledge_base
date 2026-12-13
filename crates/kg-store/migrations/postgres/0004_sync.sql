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

CREATE OR REPLACE FUNCTION kg_sync_record() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    item jsonb;
    project_name text;
    item_key text;
    category text;
    payload text;
    next_position bigint;
BEGIN
    IF TG_OP = 'DELETE' THEN item := to_jsonb(OLD); ELSE item := to_jsonb(NEW); END IF;
    project_name := COALESCE(item->>'project', item->>'name');
    IF NOT EXISTS (SELECT 1 FROM projects WHERE name = project_name) THEN RETURN NULL; END IF;
    category := COALESCE(item->>'kind', TG_TABLE_NAME);
    item_key := COALESCE(item->>'id', item->>'seq', project_name);
    IF TG_OP <> 'DELETE' THEN payload := COALESCE(item->>'body', item->>'schema_json'); END IF;
    INSERT INTO sync_state(project,position) VALUES (project_name,1)
    ON CONFLICT(project) DO UPDATE SET position=sync_state.position+1
    RETURNING position INTO next_position;
    INSERT INTO sync_events(project,position,entity,item_id,body,created)
    VALUES(project_name,next_position,category,item_key,payload,EXTRACT(EPOCH FROM clock_timestamp())::bigint);
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS kg_sync_nodes ON nodes;
CREATE TRIGGER kg_sync_nodes AFTER INSERT OR UPDATE OR DELETE ON nodes
FOR EACH ROW EXECUTE FUNCTION kg_sync_record();
DROP TRIGGER IF EXISTS kg_sync_edges ON edges;
CREATE TRIGGER kg_sync_edges AFTER INSERT OR UPDATE OR DELETE ON edges
FOR EACH ROW EXECUTE FUNCTION kg_sync_record();
DROP TRIGGER IF EXISTS kg_sync_tasks ON tasks;
CREATE TRIGGER kg_sync_tasks AFTER INSERT OR UPDATE OR DELETE ON tasks
FOR EACH ROW EXECUTE FUNCTION kg_sync_record();
DROP TRIGGER IF EXISTS kg_sync_documents ON documents;
CREATE TRIGGER kg_sync_documents AFTER INSERT OR UPDATE OR DELETE ON documents
FOR EACH ROW EXECUTE FUNCTION kg_sync_record();
DROP TRIGGER IF EXISTS kg_sync_projects ON projects;
CREATE TRIGGER kg_sync_projects AFTER UPDATE OF schema_json ON projects
FOR EACH ROW EXECUTE FUNCTION kg_sync_record();
DROP TRIGGER IF EXISTS kg_sync_journal ON journal;
CREATE TRIGGER kg_sync_journal AFTER INSERT ON journal
FOR EACH ROW EXECUTE FUNCTION kg_sync_record();
