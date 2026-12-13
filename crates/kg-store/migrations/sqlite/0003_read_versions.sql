CREATE TABLE IF NOT EXISTS kg_cache_identity (
    singleton BIGINT PRIMARY KEY,
    identity_key TEXT NOT NULL
);
INSERT INTO kg_cache_identity(singleton, identity_key) VALUES (1, lower(hex(randomblob(16))))
ON CONFLICT(singleton) DO NOTHING;

CREATE TABLE IF NOT EXISTS read_versions (
    project TEXT PRIMARY KEY REFERENCES projects(name) ON DELETE CASCADE,
    generation BIGINT NOT NULL DEFAULT 0
);
CREATE TRIGGER IF NOT EXISTS kg_version_documents_insert AFTER INSERT ON documents
BEGIN
    INSERT INTO read_versions(project, generation)
    SELECT name, 1 FROM projects WHERE name = NEW.project
    ON CONFLICT(project) DO UPDATE SET generation = read_versions.generation + 1;
END;
CREATE TRIGGER IF NOT EXISTS kg_version_documents_update AFTER UPDATE ON documents
BEGIN
    INSERT INTO read_versions(project, generation)
    SELECT name, 1 FROM projects WHERE name = NEW.project
    ON CONFLICT(project) DO UPDATE SET generation = read_versions.generation + 1;
END;
CREATE TRIGGER IF NOT EXISTS kg_version_documents_delete AFTER DELETE ON documents
BEGIN
    INSERT INTO read_versions(project, generation)
    SELECT name, 1 FROM projects WHERE name = OLD.project
    ON CONFLICT(project) DO UPDATE SET generation = read_versions.generation + 1;
END;
CREATE TRIGGER IF NOT EXISTS kg_version_projects_update AFTER UPDATE OF schema_json ON projects
BEGIN
    INSERT INTO read_versions(project, generation)
    SELECT name, 1 FROM projects WHERE name = NEW.name
    ON CONFLICT(project) DO UPDATE SET generation = read_versions.generation + 1;
END;
