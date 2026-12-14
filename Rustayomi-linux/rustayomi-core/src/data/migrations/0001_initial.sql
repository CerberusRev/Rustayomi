-- Initial schema for Rustayomi (Ticket #02).
--
-- Translated from Mihon's Sqldelight DDL (tachiyomi/data .sq files). Column
-- names match Mihon exactly so backup import/export maps fields without
-- renames. Differences from the Mihon DDL, all deliberate:
--
-- 1. NOT NULL columns carry explicit DEFAULTs so the repositories can insert
--    partial rows; Mihon's generated code always binds every column.
-- 2. The system-category delete guard (BEFORE DELETE trigger in Mihon) is not
--    expressed here: the migration runner splits statements on `;` and cannot
--    handle BEGIN...END trigger bodies. The guard lives in the category
--    repository instead, where it is unit-testable.
-- 3. SY-only sync columns are deferred; they arrive with the sync feature
--    ticket as a 0002 migration.

CREATE TABLE manga(
    id INTEGER NOT NULL PRIMARY KEY,
    source_id INTEGER NOT NULL,
    remote_url TEXT NOT NULL,
    remote_title TEXT NOT NULL,
    remote_author TEXT,
    remote_artist TEXT,
    remote_description TEXT,
    remote_genre TEXT,
    remote_status INTEGER NOT NULL DEFAULT 0,
    remote_cover TEXT,
    remote_update_strategy INTEGER NOT NULL DEFAULT 0,
    remote_memo BLOB NOT NULL DEFAULT '{}',
    remote_alt_titles TEXT NOT NULL DEFAULT '[]',
    remote_banner TEXT,
    remote_language TEXT,
    remote_original_language TEXT,
    remote_content_rating INTEGER,
    remote_rating TEXT,
    remote_reading_mode INTEGER,
    remote_external_links TEXT NOT NULL DEFAULT '[]',
    remote_extra_info TEXT NOT NULL DEFAULT '[]',
    remote_trackers TEXT NOT NULL DEFAULT '{}',
    remote_stats TEXT NOT NULL DEFAULT '{}',
    user_favorite_at INTEGER,
    user_notes TEXT NOT NULL DEFAULT '',
    user_reader_flags INTEGER NOT NULL DEFAULT 0,
    user_chapter_flags INTEGER NOT NULL DEFAULT 0,
    state_chapter_last_update INTEGER,
    state_chapter_next_update INTEGER,
    state_chapter_fetch_interval INTEGER NOT NULL DEFAULT 0,
    state_cover_last_modified INTEGER,
    state_initialized INTEGER NOT NULL DEFAULT 0,
    UNIQUE(source_id, remote_url)
);

CREATE INDEX manga_user_favorite_at_index ON manga(user_favorite_at) WHERE user_favorite_at IS NOT NULL;

CREATE TABLE chapter(
    id INTEGER NOT NULL PRIMARY KEY,
    manga_id INTEGER NOT NULL,
    remote_url TEXT NOT NULL,
    remote_name TEXT NOT NULL,
    remote_scanlators TEXT NOT NULL DEFAULT '[]',
    remote_volume TEXT,
    remote_number TEXT,
    remote_date_upload INTEGER,
    remote_order INTEGER NOT NULL,
    remote_memo BLOB NOT NULL DEFAULT '{}',
    remote_language TEXT,
    remote_content_access INTEGER NOT NULL DEFAULT 0,
    remote_unlock_at INTEGER,
    remote_note TEXT,
    remote_thumbnail TEXT,
    remote_stats TEXT NOT NULL DEFAULT '{}',
    remote_has_music INTEGER NOT NULL DEFAULT 0,
    user_read INTEGER NOT NULL DEFAULT 0,
    user_bookmark INTEGER NOT NULL DEFAULT 0,
    user_last_page_read INTEGER NOT NULL DEFAULT 0,
    state_date_fetch INTEGER NOT NULL DEFAULT 0,
    UNIQUE(manga_id, remote_url),
    FOREIGN KEY(manga_id) REFERENCES manga (id) ON DELETE CASCADE
);

CREATE INDEX chapter_state_date_fetch_index ON chapter(state_date_fetch);
CREATE INDEX chapter_unread_state_date_fetch_index ON chapter(state_date_fetch) WHERE user_read = 0;

CREATE TABLE history(
    id INTEGER NOT NULL PRIMARY KEY,
    manga_id INTEGER NOT NULL,
    chapter_id INTEGER NOT NULL UNIQUE,
    read_at INTEGER,
    read_duration INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY(manga_id) REFERENCES manga (id) ON DELETE CASCADE,
    FOREIGN KEY(chapter_id) REFERENCES chapter (id) ON DELETE CASCADE
);

CREATE INDEX history_manga_id_index ON history(manga_id);
CREATE INDEX history_read_at_index ON history(read_at);

CREATE TABLE category(
    id INTEGER NOT NULL PRIMARY KEY,
    name TEXT NOT NULL,
    `order` INTEGER NOT NULL UNIQUE,
    flags INTEGER NOT NULL DEFAULT 0
);

-- System category: empty name, sorts first, cannot be deleted (enforced by
-- the category repository, see note 2 above).
INSERT OR IGNORE INTO category(id, name, `order`, flags) VALUES (0, '', -1, 0);

CREATE TABLE manga_category(
    manga_id INTEGER NOT NULL,
    category_id INTEGER NOT NULL,
    UNIQUE(manga_id, category_id),
    FOREIGN KEY(category_id) REFERENCES category (id) ON DELETE CASCADE,
    FOREIGN KEY(manga_id) REFERENCES manga (id) ON DELETE CASCADE
);

CREATE INDEX manga_category_category_id_index ON manga_category(category_id);

CREATE TABLE source(
    id INTEGER NOT NULL PRIMARY KEY,
    name TEXT NOT NULL,
    language TEXT NOT NULL
);

CREATE TABLE manga_track(
    id INTEGER NOT NULL PRIMARY KEY,
    manga_id INTEGER NOT NULL,
    tracker_id INTEGER NOT NULL,
    remote_id INTEGER NOT NULL,
    remote_url TEXT NOT NULL,
    library_id INTEGER,
    title TEXT NOT NULL,
    last_chapter_read REAL NOT NULL DEFAULT 0,
    total_chapters INTEGER NOT NULL DEFAULT 0,
    status INTEGER NOT NULL DEFAULT 0,
    score REAL NOT NULL DEFAULT 0,
    start_date INTEGER,
    finish_date INTEGER,
    private INTEGER NOT NULL DEFAULT 0,
    UNIQUE (manga_id, tracker_id),
    FOREIGN KEY(manga_id) REFERENCES manga (id) ON DELETE CASCADE
);

CREATE INDEX manga_track_tracker_id_remote_id_index ON manga_track(tracker_id, remote_id);

CREATE TABLE extension_store(
    index_url TEXT NOT NULL PRIMARY KEY,
    name TEXT NOT NULL,
    badge_label TEXT NOT NULL DEFAULT '',
    signing_key TEXT NOT NULL DEFAULT '',
    contact_website TEXT NOT NULL DEFAULT '',
    contact_discord TEXT,
    is_legacy INTEGER NOT NULL DEFAULT 0,
    extension_list_url TEXT,
    icon_url TEXT
);

CREATE TABLE excluded_scanlator(
    manga_id INTEGER NOT NULL,
    scanlator TEXT NOT NULL,
    UNIQUE(manga_id, scanlator),
    FOREIGN KEY(manga_id) REFERENCES manga (id) ON DELETE CASCADE
);
