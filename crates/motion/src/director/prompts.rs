use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::manifest::MotionManifest;

pub const PROMPT_SYSTEM: &str = include_str!("../../prompts/director/v4.system.md");
pub const PROMPT_SUGGEST_CONCEPTS: &str =
    include_str!("../../prompts/director/v3.suggest_concepts.md");
pub const PROMPT_GENERATE_PLAN: &str =
    include_str!("../../prompts/director/v4.generate_plan.md");
pub const PROMPT_REVISE_BEAT: &str = include_str!("../../prompts/director/v3.revise_beat.md");
pub const PROMPT_HOOK_TEXT: &str = include_str!("../../prompts/director/v3.hook_text.md");

#[derive(Default)]
pub struct PromptManager {
    manifest: MotionManifest,
}

impl PromptManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_manifest(manifest: MotionManifest) -> Self {
        Self { manifest }
    }

    /// Menghitung versi prompt berbasis hash isi prompt (§9.2, PRD v3.0, v4.1)
    pub fn prompt_version(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(PROMPT_SYSTEM.as_bytes());
        hasher.update(PROMPT_GENERATE_PLAN.as_bytes());
        let hash = format!("{:x}", hasher.finalize());
        format!("{}:{}", crate::spec::CURRENT_PROMPT_VERSION, &hash[..8])
    }

    /// System instruction murni tanpa interpolasi transkrip (mencegah prompt injection)
    pub fn build_system_instruction(&self) -> String {
        PROMPT_SYSTEM.to_string()
    }

    /// User prompt untuk suggest_concepts dengan transkrip sebagai payload JSON aman
    pub fn build_suggest_concepts_prompt(&self, transcript: &str, brief: Option<&Value>) -> String {
        let manifest_val = self.manifest.summary_value();
        let brief_val = brief.cloned().unwrap_or_else(|| json!({}));

        json!({
            "task": "suggest_concepts",
            "transcript_words": transcript,
            "brief": brief_val,
            "manifest": manifest_val,
            "constraints": {
                "count": 3
            }
        })
        .to_string()
    }

    /// User prompt untuk generate_plan dengan injeksi kartu batasan S1 dan Style Pack v4.1
    pub fn build_generate_plan_prompt(
        &self,
        concept_id: Option<&str>,
        transcript: &str,
        brief: Option<&Value>,
    ) -> String {
        self.build_styled_plan_prompt(concept_id, transcript, brief, None)
    }

    /// Prompt plan yang mengikuti aturan gaya klip (grafis, family, arahan kreatif).
    pub fn build_styled_plan_prompt(
        &self,
        concept_id: Option<&str>,
        transcript: &str,
        brief: Option<&Value>,
        style: Option<&crate::style::ClipStyle>,
    ) -> String {
        if let Some(style) = style.filter(|s| !s.graphics.enabled) {
            return Self::build_no_graphics_prompt(transcript, style);
        }
        let mut prompt = self.build_graphics_plan_prompt(concept_id, transcript, brief);
        if let Some(style) = style {
            let mut extra = vec![format!("Gaya klip: {} — {}", style.name, style.description)];
            if !style.director_notes.trim().is_empty() {
                extra.push(format!("Arahan kreatif gaya: {}", style.director_notes.trim()));
            }
            if !style.graphics.families.is_empty() {
                let fams: Vec<String> = style
                    .graphics
                    .families
                    .iter()
                    .filter_map(|f| serde_json::to_value(f).ok())
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect();
                extra.push(format!("Gaya ini HANYA boleh memakai family: {}. Beat lain biarkan mode 'plain' (video pembicara saja).", fams.join(", ")));
            }
            if !style.graphics.annotations {
                extra.push("Gaya ini TIDAK memakai 'annotations'.".into());
            }
            if !style.graphics.micro_items {
                extra.push("Gaya ini TIDAK memakai 'micro_items'.".into());
            }
            prompt["style"] = json!({ "id": style.id, "name": style.name });
            if let Some(reqs) = prompt.get_mut("requirements").and_then(|r| r.as_array_mut()) {
                reqs.extend(extra.into_iter().map(Value::String));
            }
        }
        prompt.to_string()
    }

    fn build_no_graphics_prompt(transcript: &str, style: &crate::style::ClipStyle) -> String {
        let mut requirements = vec![
            "Gaya ini TANPA grafis. Setiap beat WAJIB mode 'plain' dan TIDAK berisi custom.layers, micro_items, annotations, maupun transisi.".to_string(),
            "Bagi transkrip menjadi beat per frasa/kalimat 2–5 detik yang menyambung dari 0ms sampai akhir klip.".to_string(),
            "Untuk SETIAP beat isi content.emphasis_words dengan TEPAT 1 kata yang paling bermakna atau emosional di frasa itu, ditulis persis seperti diucapkan (tanpa tag waktu). Renderer menampilkannya jauh lebih besar dari kata lain, jadi pilih yang membuat penonton merasakan maksudnya.".to_string(),
            "Hindari kata fungsi (yang, dan, di, itu, ini, kalau, jadi) sebagai kata penekanan.".to_string(),
            "Isi camera_keyframes HANYA pada momen emosional, pernyataan tegas, atau punchline (zoom 1.15–1.4, x/y 0).".to_string(),
            "Field 'family' tetap diisi (wajib skema) tetapi diabaikan renderer; pakai 'portrait_broll_duotone'.".to_string(),
        ];
        if !style.director_notes.trim().is_empty() {
            requirements.push(format!("Arahan kreatif gaya: {}", style.director_notes.trim()));
        }
        json!({
            "task": "generate_motion_plan",
            "style": { "id": style.id, "name": style.name, "description": style.description },
            "transcript_words": transcript,
            "requirements": requirements,
            "constraints": { "min_beats": 3, "max_beats": crate::validator::MAX_BEATS }
        })
        .to_string()
    }

    fn build_graphics_plan_prompt(
        &self,
        concept_id: Option<&str>,
        transcript: &str,
        brief: Option<&Value>,
    ) -> Value {
        let manifest_val = self.manifest.summary_value();
        let brief_val = brief.cloned().unwrap_or_else(|| json!({}));

        let mut sampler = super::sampler::ConstraintSampler::default()
            .with_seed(crate::resolve::compute_seed(transcript, "prompt_cards"));
        let cards = sampler.sample_clip_plan(6);

        json!({
            "task": "generate_motion_plan",
            "concept_id": concept_id,
            "style_pack_id": "editorial_light",
            "transcript_words": transcript,
            "brief": brief_val,
            "manifest": manifest_val,
            "constraint_cards": cards,
            "few_shot_examples": [
                {
                    "transcript": "Lu kerja 8 jam sehari tapi tabungan segitu aja? Nih 3 langkah naikin aset lu.",
                    "sample_beats": [
                        {
                            "beat_id": "beat_001",
                            "start_ms": 0,
                            "end_ms": 2400,
                            "family": "portrait_broll_duotone",
                            "why": "Sindiran tajam realitas dengan zoom in tegas",
                            "content": { "headline": ["LU", "KERJA", "8 JAM"], "emphasis_words": ["8 JAM"] }
                        },
                        {
                            "beat_id": "beat_002",
                            "start_ms": 2400,
                            "end_ms": 5100,
                            "family": "hand_circle_emphasis",
                            "why": "Lingkaran spidol merah melingkari kata SEGITU AJA",
                            "content": { "headline": ["TABUNGAN", "SEGITU", "AJA"], "emphasis_words": ["SEGITU AJA"] },
                            "annotations": [
                                { "annotation_type": "HAND_DRAWN_RED_OVAL", "target_id": "SEGITU AJA", "appear_t": 2.7, "duration": 0.38, "sfx": "marker_draw" }
                            ]
                        },
                        {
                            "beat_id": "beat_003",
                            "start_ms": 5100,
                            "end_ms": 8500,
                            "family": "interlude_icon_row",
                            "why": "Tiga langkah naikin aset dengan kanvas studio dan barisan ikon bertahap",
                            "enter_transition": { "transition_type": "PAPER_SLIDE_UP", "duration": 0.28, "sfx": "paper_slide" },
                            "exit_transition": { "transition_type": "FILM_BURN_FLASH", "duration": 0.35, "sfx": "film_burn" },
                            "micro_items": [
                                { "id": "step_1", "label": "KERJA", "icon": "laptop_work", "appear_t": 5.4, "sfx": "pop_bubble" },
                                { "id": "step_2", "label": "INVESTASI", "icon": "money_stack", "appear_t": 6.1, "sfx": "pop_bubble" },
                                { "id": "step_3", "label": "KOMPOUND", "icon": "chart_growth", "appear_t": 6.8, "sfx": "pop_bubble" }
                            ]
                        }
                    ]
                }
            ],
            "requirements": [
                "WAJIB merancang minimal 3 hingga 10 beats berkesinambungan yang mencakup seluruh rentang transkrip dari awal (0ms) sampai akhir video (end_ms beat terakhir = total durasi video).",
                "Array 'beats' DILARANG KOSONG.",
                "DILARANG KERAS menghasilkan beat statis/template (PUNCH_IN -> SPLIT -> PAN -> STATIC).",
                "Setiap beat WAJIB memiliki 'family' yang valid dari 8 Famili Komposisi: 'portrait_broll_duotone', 'quote_serif_over_blur', 'interlude_icon_row', 'icon_hero_zoom', 'hand_circle_emphasis', 'badge_pills', 'duotone_flash_hit', 'vignette_title_card'.",
                "Untuk beat interlude_icon_row dan badge_pills: WAJIB menyertakan 'micro_items' (dengan id ikon seperti: 'deal_handshake', 'money_stack', 'chart_growth', 'university', 'reading', 'house') dan sfx 'pop_bubble'.",
                "Untuk penekanan angka/kata kunci penting: WAJIB menyertakan 'annotations' dengan tipe 'HAND_DRAWN_RED_OVAL' atau 'SKETCH_ARROW_CURVED' dan sfx 'marker_draw'.",
                "Sertakan 'enter_transition' (PAPER_SLIDE_UP, ZOOM_IN_BOUNCE) dan 'exit_transition' (FILM_BURN_FLASH) serta 'camera_keyframes' untuk transisi dan zoom dinamis sekelas @rafzzedit.",
                "Tentukan 'mode' ('generative' atau 'template'), 'content' (headline, number, list_items), 'custom' (video transform & layers), dan 'why' (alasan visual sinematik).",
                "Pilihlah ID famili dan tipografi yang berbeda antar-beat berturutan agar video selalu dinamis dan kaya visual."
            ],
            "constraints": {
                "min_beats": 3,
                "max_beats": crate::validator::MAX_BEATS,
                "max_primitives_per_beat": 20
            }
        })
    }

    /// User prompt untuk revise_beat
    pub fn build_revise_beat_prompt(&self, beat_id: &str, instruction: &str) -> String {
        let manifest_val = self.manifest.summary_value();

        json!({
            "task": "revise_beat",
            "beat_id": beat_id,
            "instruction": instruction,
            "manifest": manifest_val
        })
        .to_string()
    }

    /// User prompt untuk hook_text
    pub fn build_hook_text_prompt(&self, transcript: &str) -> String {
        json!({
            "task": "generate_hook_text",
            "transcript": transcript,
            "constraints": {
                "max_words": 6
            }
        })
        .to_string()
    }

    pub fn manifest(&self) -> &MotionManifest {
        &self.manifest
    }
}
