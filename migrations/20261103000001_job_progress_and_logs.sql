-- Migration: Add progress, stage, stage_label, and logs to jobs table
ALTER TABLE jobs ADD COLUMN IF NOT EXISTS stage text DEFAULT 'queued';
ALTER TABLE jobs ADD COLUMN IF NOT EXISTS progress real DEFAULT 0.0;
ALTER TABLE jobs ADD COLUMN IF NOT EXISTS stage_label text DEFAULT 'Menunggu antrean...';
ALTER TABLE jobs ADD COLUMN IF NOT EXISTS logs jsonb DEFAULT '[]'::jsonb;

