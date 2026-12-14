-- Migration 0002: Add chapter_page_refresh table for per-chapter page refresh tracking
--
-- This table tracks the refresh status of each page within a chapter,
-- enabling full chapter refresh operations that re-fetch ALL failed pages
-- at once rather than just the current page.
--
-- Based on the ChapterPageRefresh schema from .scratch/features/03-chapter-refresh.md

CREATE TABLE IF NOT EXISTS chapter_page_refresh (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    chapter_id INTEGER NOT NULL,
    page_number INTEGER NOT NULL,
    refresh_status TEXT NOT NULL DEFAULT 'NotAttempted',
    last_attempted_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    error_message TEXT,
    UNIQUE(chapter_id, page_number)
);

-- Index for fast lookups by chapter
CREATE INDEX IF NOT EXISTS chapter_page_refresh_chapter_id_index ON chapter_page_refresh(chapter_id);
CREATE INDEX IF NOT EXISTS chapter_page_refresh_status_index ON chapter_page_refresh(refresh_status);