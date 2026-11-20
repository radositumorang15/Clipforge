-- Optimistic concurrency untuk edit_spec / motion_spec.
ALTER TABLE clips
  ADD COLUMN IF NOT EXISTS edit_rev bigint NOT NULL DEFAULT 0;

ALTER TABLE clips
  ADD COLUMN IF NOT EXISTS motion_rev bigint NOT NULL DEFAULT 0;
