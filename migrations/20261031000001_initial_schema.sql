-- Initial schema for ClipForge
-- PRD Section 8: Desain database PostgreSQL

CREATE EXTENSION IF NOT EXISTS "pgcrypto";

-- Fallback for uuidv7 if not natively provided by PostgreSQL engine
DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_proc WHERE proname = 'uuidv7') THEN
    CREATE OR REPLACE FUNCTION uuidv7() RETURNS uuid AS $func$
      SELECT gen_random_uuid();
    $func$ LANGUAGE sql;
  END IF;
END $$;

-- Table: sources (Video sumber, hash, path proxy)
CREATE TABLE IF NOT EXISTS sources (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  path text NOT NULL,
  sha256 bytea NOT NULL UNIQUE,
  duration_s numeric(10,2),
  proxy_audio_path text,
  proxy_video_path text,
  rights_confirmed_at timestamptz,
  status text NOT NULL DEFAULT 'new',  -- new, analyzing, ready, failed
  options jsonb NOT NULL DEFAULT '{}'::jsonb, -- mode, aspect ratio, crop mode, language, resolution
  created_at timestamptz NOT NULL DEFAULT now()
);

-- Table: transcript_words (Kata dengan timestamp)
CREATE TABLE IF NOT EXISTS transcript_words (
  source_id uuid NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  idx int NOT NULL,
  start_s numeric(10,3) NOT NULL,
  end_s numeric(10,3) NOT NULL,
  word text NOT NULL,
  PRIMARY KEY (source_id, idx)
);

-- Table: score_weights (Versi bobot scoring)
CREATE TABLE IF NOT EXISTS score_weights (
  version int PRIMARY KEY,
  weights jsonb NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);

-- Table: clips (Kandidat, skor, fitur jsonb, state, metadata)
CREATE TABLE IF NOT EXISTS clips (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  source_id uuid NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  start_s numeric(10,3) NOT NULL,
  end_s numeric(10,3) NOT NULL,
  score real NOT NULL,
  features jsonb NOT NULL,             -- skor per sinyal, panjang hook, dll
  reason text,
  state text NOT NULL DEFAULT 'candidate',  -- candidate, approved, rejected, rendered, uploaded
  render_path text,
  title text,
  description text,
  hashtags text[],
  edit_spec jsonb NOT NULL DEFAULT '{}'::jsonb, -- format, audio, text, effects, overlay, captions
  created_at timestamptz NOT NULL DEFAULT now(),
  CHECK (end_s > start_s)
);
CREATE INDEX IF NOT EXISTS clips_source_score_idx ON clips (source_id, score DESC);
CREATE INDEX IF NOT EXISTS clips_state_idx ON clips (state);

-- Table: jobs (Antrean kerja PostgreSQL dengan SKIP LOCKED)
CREATE TABLE IF NOT EXISTS jobs (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  kind text NOT NULL,                  -- ingest, transcribe, analyze, render, upload, sync_analytics
  payload jsonb NOT NULL,
  state text NOT NULL DEFAULT 'queued',  -- queued, running, done, failed
  attempts int NOT NULL DEFAULT 0,
  run_at timestamptz NOT NULL DEFAULT now(),
  locked_at timestamptz,
  last_error text,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS jobs_state_run_at_idx ON jobs (state, run_at);

-- Table: channel_accounts (Akun channel YouTube/TikTok, refresh token terenkripsi)
CREATE TABLE IF NOT EXISTS channel_accounts (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  platform text NOT NULL DEFAULT 'youtube',
  channel_id text NOT NULL,
  refresh_token_enc bytea NOT NULL,
  scopes text[] NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (platform, channel_id)
);

-- Table: uploads (Upload per clip, status, jadwal, session URI resumable)
CREATE TABLE IF NOT EXISTS uploads (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  clip_id uuid NOT NULL REFERENCES clips(id),
  account_id uuid NOT NULL REFERENCES channel_accounts(id),
  platform text NOT NULL DEFAULT 'youtube',
  platform_post_id text,
  youtube_video_id text UNIQUE,
  privacy text NOT NULL DEFAULT 'private',
  publish_at timestamptz,
  state text NOT NULL DEFAULT 'pending',  -- pending, uploading, processing, live, failed
  session_uri text,                    -- sesi upload resumable
  arms jsonb,                          -- varian eksperimen yang dipakai
  uploaded_at timestamptz
);

-- Table: analytics_daily (Metrik harian per upload)
CREATE TABLE IF NOT EXISTS analytics_daily (
  upload_id uuid NOT NULL REFERENCES uploads(id) ON DELETE CASCADE,
  day date NOT NULL,
  views bigint,
  engaged_views bigint,
  avg_view_pct real,
  avg_view_duration_s real,
  subscribers_gained int,
  PRIMARY KEY (upload_id, day)
);

-- Table: experiments (Statistik bandit per arm)
CREATE TABLE IF NOT EXISTS experiments (
  name text NOT NULL,                  -- duration, upload_hour, title_style
  arm text NOT NULL,
  pulls int NOT NULL DEFAULT 0,
  reward_sum double precision NOT NULL DEFAULT 0,
  PRIMARY KEY (name, arm)
);

-- Table: review_decisions (Catatan keputusan review untuk feedback loop)
CREATE TABLE IF NOT EXISTS review_decisions (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  clip_id uuid NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  decision text NOT NULL,              -- approved, rejected, trimmed
  trim_start_s numeric(10,3),
  trim_end_s numeric(10,3),
  features_snapshot jsonb NOT NULL,
  weights_version int REFERENCES score_weights(version),
  decided_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS review_decisions_clip_id_idx ON review_decisions (clip_id);

-- Table: notifications (Notifikasi ke desktop dan mobile lewat WebSocket)
CREATE TABLE IF NOT EXISTS notifications (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  kind text NOT NULL,                  -- job_done, job_failed, upload_failed, quota_exhausted
  payload jsonb NOT NULL,
  read_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS notifications_read_created_idx ON notifications (read_at, created_at DESC);

-- Table: brand_kits (Brand kit watermark / logo)
CREATE TABLE IF NOT EXISTS brand_kits (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  name text NOT NULL,
  spec jsonb NOT NULL,
  logo_path text,
  created_at timestamptz NOT NULL DEFAULT now()
);

-- Table: style_presets (Preset caption, hook, color)
CREATE TABLE IF NOT EXISTS style_presets (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  kind text NOT NULL,                  -- caption, hook, color
  name text NOT NULL,
  spec jsonb NOT NULL,
  builtin boolean NOT NULL DEFAULT false,
  UNIQUE (kind, name)
);

-- Insert initial default score weights (PRD Bagian 11)
INSERT INTO score_weights (version, weights, created_at)
VALUES (
  1,
  '{"audio_energy": 0.25, "scene_motion": 0.15, "audio_event": 0.15, "visual_epic": 0.20, "text_hook": 0.25}'::jsonb,
  now()
) ON CONFLICT (version) DO NOTHING;

