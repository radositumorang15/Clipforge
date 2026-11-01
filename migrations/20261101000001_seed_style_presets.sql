-- Seed builtin style presets for captions (PRD Section 16.1, FR-34, FR-53)
INSERT INTO style_presets (kind, name, spec, builtin)
VALUES
(
  'caption',
  'futuristic',
  '{
    "font": { "family": "Montserrat", "weight": 800, "size_px": 88 },
    "colors": { "text": "#FFFFFF", "active": "#FFE600", "outline": "#000000", "shadow": "#00000099" },
    "outline_px": 6,
    "shadow_px": 2,
    "position": { "align": "bottom_center", "y": 0.72, "margin_x_px": 60 },
    "grouping": { "max_words": 3, "max_chars_per_line": 18, "max_lines": 2, "gap_break_ms": 300, "min_page_ms": 250 },
    "animation": { "type": "pop", "scale": 1.12 },
    "uppercase": true
  }'::jsonb,
  true
),
(
  'caption',
  'bold_bounce',
  '{
    "font": { "family": "Montserrat", "weight": 900, "size_px": 92 },
    "colors": { "text": "#FFFFFF", "active": "#00FFA3", "outline": "#000000", "shadow": "#000000B3" },
    "outline_px": 7,
    "shadow_px": 3,
    "position": { "align": "bottom_center", "y": 0.72, "margin_x_px": 60 },
    "grouping": { "max_words": 2, "max_chars_per_line": 16, "max_lines": 2, "gap_break_ms": 280, "min_page_ms": 220 },
    "animation": { "type": "pop", "scale": 1.15 },
    "uppercase": true
  }'::jsonb,
  true
),
(
  'caption',
  'classic_clean',
  '{
    "font": { "family": "Arial", "weight": 700, "size_px": 76 },
    "colors": { "text": "#E2E8F0", "active": "#FFFFFF", "outline": "#0F172A", "shadow": "#00000066" },
    "outline_px": 4,
    "shadow_px": 1,
    "position": { "align": "bottom_center", "y": 0.75, "margin_x_px": 80 },
    "grouping": { "max_words": 4, "max_chars_per_line": 24, "max_lines": 2, "gap_break_ms": 350, "min_page_ms": 300 },
    "animation": { "type": "none", "scale": 1.0 },
    "uppercase": false
  }'::jsonb,
  true
),
(
  'caption',
  'highlight_box',
  '{
    "font": { "family": "Montserrat", "weight": 800, "size_px": 84 },
    "colors": { "text": "#FFFFFF", "active": "#FF3B30", "outline": "#000000", "shadow": "#000000CC" },
    "outline_px": 6,
    "shadow_px": 3,
    "position": { "align": "bottom_center", "y": 0.70, "margin_x_px": 60 },
    "grouping": { "max_words": 3, "max_chars_per_line": 18, "max_lines": 2, "gap_break_ms": 300, "min_page_ms": 250 },
    "animation": { "type": "pop", "scale": 1.10 },
    "uppercase": true
  }'::jsonb,
  true
),
(
  'caption',
  'minimal_sub',
  '{
    "font": { "family": "Geist", "weight": 700, "size_px": 72 },
    "colors": { "text": "#F8FAFC", "active": "#38BDF8", "outline": "#020617", "shadow": "#00000080" },
    "outline_px": 4,
    "shadow_px": 2,
    "position": { "align": "bottom_center", "y": 0.78, "margin_x_px": 60 },
    "grouping": { "max_words": 5, "max_chars_per_line": 26, "max_lines": 2, "gap_break_ms": 400, "min_page_ms": 350 },
    "animation": { "type": "none", "scale": 1.0 },
    "uppercase": false
  }'::jsonb,
  true
)
ON CONFLICT (kind, name) DO UPDATE
SET spec = EXCLUDED.spec, builtin = EXCLUDED.builtin;

