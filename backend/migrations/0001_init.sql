PRAGMA foreign_keys = ON;

CREATE TABLE users (
    id TEXT PRIMARY KEY NOT NULL,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'user')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE rooms (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE tables (
    id TEXT PRIMARY KEY NOT NULL,
    room_id TEXT NOT NULL REFERENCES rooms(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    UNIQUE(room_id, name)
);

CREATE TABLE seats (
    id TEXT PRIMARY KEY NOT NULL,
    table_id TEXT NOT NULL REFERENCES tables(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    user_id TEXT UNIQUE REFERENCES users(id) ON DELETE SET NULL,
    UNIQUE(table_id, name)
);

CREATE TABLE tasks (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'todo' CHECK (status IN ('todo', 'in_progress', 'done')),
    room_id TEXT NOT NULL REFERENCES rooms(id) ON DELETE RESTRICT,
    assignment_type TEXT NOT NULL CHECK (assignment_type IN ('group', 'individual')),
    table_id TEXT REFERENCES tables(id) ON DELETE RESTRICT,
    seat_id TEXT REFERENCES seats(id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK (
        (assignment_type = 'group' AND table_id IS NOT NULL AND seat_id IS NULL) OR
        (assignment_type = 'individual' AND seat_id IS NOT NULL AND table_id IS NULL)
    )
);

CREATE TABLE subtasks (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    completed INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_tables_room ON tables(room_id);
CREATE INDEX idx_seats_table ON seats(table_id);
CREATE INDEX idx_seats_user ON seats(user_id);
CREATE INDEX idx_tasks_room ON tasks(room_id);
CREATE INDEX idx_tasks_table ON tasks(table_id);
CREATE INDEX idx_tasks_seat ON tasks(seat_id);
CREATE INDEX idx_subtasks_task ON subtasks(task_id);
