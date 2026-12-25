-- A host asks for the runs of its own program's commands (ADR-0334, amended
-- 2026-12-24), so those of others, which it leaves where they are, cost it
-- nothing: it reads each command's earliest runs from here. In place of the
-- index by time alone, which a plan may take instead, to read them all.
DROP INDEX schedules_due;
CREATE INDEX schedules_by_command ON schedules (command, due_ms, id) WHERE failed IS NULL;
