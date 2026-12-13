CREATE TABLE IF NOT EXISTS kg_cache_identity (
    singleton BIGINT PRIMARY KEY,
    identity_key TEXT NOT NULL
);
INSERT INTO kg_cache_identity(singleton, identity_key) VALUES (1, md5(random()::text || clock_timestamp()::text))
ON CONFLICT(singleton) DO NOTHING;

CREATE TABLE IF NOT EXISTS read_versions (
    project TEXT PRIMARY KEY REFERENCES projects(name) ON DELETE CASCADE,
    generation BIGINT NOT NULL DEFAULT 0
);
CREATE OR REPLACE FUNCTION kg_version_documents_insert() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO read_versions(project, generation)
    SELECT name, 1 FROM projects WHERE name = NEW.project
    ON CONFLICT(project) DO UPDATE SET generation = read_versions.generation + 1;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS kg_version_documents_insert ON documents;
CREATE TRIGGER kg_version_documents_insert AFTER INSERT ON documents
FOR EACH ROW EXECUTE FUNCTION kg_version_documents_insert();
CREATE OR REPLACE FUNCTION kg_version_documents_update() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO read_versions(project, generation)
    SELECT name, 1 FROM projects WHERE name = NEW.project
    ON CONFLICT(project) DO UPDATE SET generation = read_versions.generation + 1;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS kg_version_documents_update ON documents;
CREATE TRIGGER kg_version_documents_update AFTER UPDATE ON documents
FOR EACH ROW EXECUTE FUNCTION kg_version_documents_update();
CREATE OR REPLACE FUNCTION kg_version_documents_delete() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO read_versions(project, generation)
    SELECT name, 1 FROM projects WHERE name = OLD.project
    ON CONFLICT(project) DO UPDATE SET generation = read_versions.generation + 1;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS kg_version_documents_delete ON documents;
CREATE TRIGGER kg_version_documents_delete AFTER DELETE ON documents
FOR EACH ROW EXECUTE FUNCTION kg_version_documents_delete();
CREATE OR REPLACE FUNCTION kg_version_projects_update() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO read_versions(project, generation)
    SELECT name, 1 FROM projects WHERE name = NEW.name
    ON CONFLICT(project) DO UPDATE SET generation = read_versions.generation + 1;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS kg_version_projects_update ON projects;
CREATE TRIGGER kg_version_projects_update AFTER UPDATE OF schema_json ON projects
FOR EACH ROW EXECUTE FUNCTION kg_version_projects_update();
