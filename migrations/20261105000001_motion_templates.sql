-- Migration 20261105000001_motion_templates.sql
-- Smart Template Library & Bandit Feedback Loop (PRD v4 §3)

CREATE TABLE IF NOT EXISTS motion_templates (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  name text NOT NULL,
  signature text NOT NULL UNIQUE,
  family text NOT NULL,
  status text NOT NULL DEFAULT 'candidate' CHECK (status IN ('candidate', 'saved', 'favorite', 'archived')),
  slots jsonb NOT NULL DEFAULT '{}'::jsonb,
  custom jsonb NOT NULL DEFAULT '{}'::jsonb,
  axes jsonb NOT NULL DEFAULT '{}'::jsonb,
  usage_count integer NOT NULL DEFAULT 0,
  exploration_weight double precision NOT NULL DEFAULT 1.0,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS motion_templates_status_idx
  ON motion_templates (status);

CREATE INDEX IF NOT EXISTS motion_templates_family_idx
  ON motion_templates (family);

