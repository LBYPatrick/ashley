CREATE TABLE IF NOT EXISTS invocations (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 timestamp TEXT NOT NULL,
 skill TEXT NOT NULL,
 question TEXT NOT NULL DEFAULT '',
 cwd TEXT NOT NULL DEFAULT '',
 permission TEXT NOT NULL DEFAULT 'default',
 detached INTEGER NOT NULL DEFAULT 0,
 session_id TEXT NOT NULL DEFAULT '',
 exit_code INTEGER DEFAULT NULL,
 duration_s REAL DEFAULT NULL,
 outcome TEXT NOT NULL DEFAULT 'unknown',
 agent_type TEXT NOT NULL DEFAULT 'claude',
 agent_session_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_invocations_timestamp ON invocations(timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_invocations_skill ON invocations(skill);