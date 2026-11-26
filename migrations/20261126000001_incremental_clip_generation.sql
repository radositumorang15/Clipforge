-- Incremental clip generation batches & duplicate fingerprint tracking
CREATE TABLE IF NOT EXISTS clip_generation_batches (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  source_id uuid NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  job_id uuid,
  mode text NOT NULL DEFAULT 'append',
  target_count int NOT NULL,
  existing_count int NOT NULL DEFAULT 0,
  requested_delta int NOT NULL DEFAULT 0,
  generated_count int NOT NULL DEFAULT 0,
  status text NOT NULL DEFAULT 'running',
  reason text,
  created_at timestamptz NOT NULL DEFAULT now(),
  completed_at timestamptz
);

CREATE INDEX IF NOT EXISTS clip_gen_batches_source_idx
  ON clip_generation_batches (source_id, created_at DESC);

ALTER TABLE clips
  ADD COLUMN IF NOT EXISTS generation_batch_id uuid REFERENCES clip_generation_batches(id) ON DELETE SET NULL,
  ADD COLUMN IF NOT EXISTS fingerprint text;

CREATE INDEX IF NOT EXISTS clips_source_fp_idx
  ON clips (source_id, fingerprint)
  WHERE fingerprint IS NOT NULL;
