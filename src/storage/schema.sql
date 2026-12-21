PRAGMA application_id = 0x4C4E4F54;
PRAGMA user_version = 1;

CREATE TABLE preferences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    options TEXT NOT NULL CHECK (json_valid(options))
) STRICT;

-- ID 1 is active. The empty folder denotes the portable Notes directory.
CREATE TABLE libraries (
    id INTEGER PRIMARY KEY,
    folder TEXT NOT NULL UNIQUE,
    sort TEXT NOT NULL,
    descending INTEGER NOT NULL CHECK (descending IN (0, 1))
) STRICT;

CREATE TABLE manual_order (
    library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    path TEXT NOT NULL,
    PRIMARY KEY (library_id, ordinal),
    UNIQUE (library_id, path)
) WITHOUT ROWID, STRICT;

CREATE TABLE recent (
    ordinal INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE
) STRICT;

CREATE TABLE documents (
    ordinal INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    size INTEGER NOT NULL,
    modified_ms INTEGER NOT NULL,
    caret INTEGER NOT NULL,
    top INTEGER NOT NULL,
    sticky TEXT CHECK (json_valid(sticky))
) STRICT;
