-- Pre-Export settings are stored in sources.options so older projects remain
-- compatible while the API and pipeline share one versioned JSON contract.
UPDATE sources
SET options = options || jsonb_build_object(
  'target_clip_count', COALESCE(options->'target_clip_count', '10'::jsonb),
  'duration_preset', COALESCE(options->'duration_preset', '"auto"'::jsonb),
  'niche', COALESCE(options->'niche', '"general"'::jsonb),
  'video_goal', COALESCE(options->'video_goal', '"viral"'::jsonb),
  'target_audience', COALESCE(options->'target_audience', '""'::jsonb),
  'custom_prompt', COALESCE(options->'custom_prompt', '""'::jsonb),
  'aspect_ratio', COALESCE(options->'aspect_ratio', '"9:16"'::jsonb),
  'background_mode', COALESCE(options->'background_mode', '"blur"'::jsonb),
  'layout', COALESCE(options->'layout', '"auto_frame"'::jsonb),
  'export_resolution', COALESCE(options->'export_resolution', '"1080p"'::jsonb)
)
WHERE options IS NOT NULL;
