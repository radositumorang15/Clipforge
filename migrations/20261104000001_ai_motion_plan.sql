-- AI motion plan metadata. Additive migration; existing clips remain readable.
ALTER TABLE clips
  ADD COLUMN IF NOT EXISTS motion_spec jsonb NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE clips
  ADD COLUMN IF NOT EXISTS motion_schema_version text NOT NULL DEFAULT 'motion_plan/1';

ALTER TABLE clips
  ADD COLUMN IF NOT EXISTS hook_headline text;

CREATE TABLE IF NOT EXISTS ai_settings (
  id smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
  billing_tier text NOT NULL DEFAULT 'free',
  allow_paid_models boolean NOT NULL DEFAULT false,
  redact_pii boolean NOT NULL DEFAULT true,
  consent_free_tier boolean NOT NULL DEFAULT false,
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS ai_usage_log (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  timestamp timestamptz NOT NULL DEFAULT now(),
  task text NOT NULL,
  model text NOT NULL,
  tier text NOT NULL,
  latency_ms bigint NOT NULL DEFAULT 0,
  prompt_tokens integer NOT NULL DEFAULT 0,
  output_tokens integer NOT NULL DEFAULT 0,
  thought_tokens integer NOT NULL DEFAULT 0,
  est_cost_usd double precision NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS ai_usage_log_timestamp_idx
  ON ai_usage_log (timestamp DESC);
