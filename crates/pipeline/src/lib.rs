use clipforge_core::{

    AppConfig, Brief, ClipFeatures, ClipSignals, CoreError, Goal,

};

pub mod remote_worker;
pub mod storage;

use clipforge_db::DbPool;

use clipforge_llm::{fallback_action_metadata, Llm, OllamaLlm};

use clipforge_media::caption::{

    CaptionEditSpec, CaptionPage, CaptionPresetSpec, TranscriptWord, generate_ass, generate_ass_full,

    generate_caption_behind_ass, get_builtin_preset, group_caption_pages, parse_user_overlays,

};

use clipforge_media::motion_scene::{build_motion_scene, resolve_motion_spec, words_from_pages};
use clipforge_media::text_layout::{TextLayout, describe as describe_text_layout};
use clipforge_media::transform::BaseFill;
use clipforge_media::{
    behind_media_spans, close_footage_tail, cold_open_range, edit_has_behind_media, hook_footage_head,
    merge_spans, FaceSample, FaceTrack,
    FfmpegMedia, ManualAngle, MediaOverlay, MotionRenderOptions, MotionScene, ResolvedMotionPlan,
    TimedEffect, TimelineSfx,
};

/// Data motion siap render untuk satu klip.
struct PreparedMotion {
    plan: Option<ResolvedMotionPlan>,
    scene: Option<MotionScene>,
    face: Option<FaceTrack>,
    effects: Vec<TimedEffect>,
    media: Vec<MediaOverlay>,
    timeline_sfx: Vec<TimelineSfx>,
    angles: Vec<ManualAngle>,
    ass_written: bool,
    /// ASS caption lockup untuk layer di belakang person-matte (`caption_behind`).
    behind_captions_ass: Option<PathBuf>,
    /// `motion_spec` setelah koreksi kata transkrip — wajib untuk hook_behind & text-layout.
    fixed_spec: serde_json::Value,
    /// Reframe kamera L/R mengikuti selang-seling teks (t_s, bias).
    face_bias_schedule: Vec<(f64, f64)>,
}

impl PreparedMotion {
    fn options(&self, time_offset_s: f64) -> MotionRenderOptions<'_> {
        MotionRenderOptions {
            resolved: self.plan.as_ref(),
            scene: self.scene.as_ref(),
            face_track: self.face.as_ref(),
            time_offset_s,
            progress: None,
            effects: &self.effects,
            media: &self.media,
            timeline_sfx: &self.timeline_sfx,
            base_output: None,
            clean_output: None,
            angles: &self.angles,
            draft: false,
            split_face_frac: None,
            split_horizontal: false,
            split_face_first: true,
            face_bias_schedule: &self.face_bias_schedule,
        }
    }

    fn options_with_edit(
        &self,
        time_offset_s: f64,
        edit_spec: &serde_json::Value,
    ) -> MotionRenderOptions<'_> {
        let mut opts = self.options(time_offset_s);
        apply_gaming_layout(&mut opts, edit_spec);
        opts
    }
}

/// Samakan bake dengan Live: di mode gaming, isi celah tanpa angle split
/// memakai default facecam/game (Live memakai fallback yang sama).
fn is_gaming_composition_active(edit_spec: &serde_json::Value) -> bool {
    edit_spec.get("gaming_composition").is_some()
        && edit_spec
            .get("gaming_composition_active")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
}

fn ensure_gaming_split_angles(
    angles: &mut Vec<ManualAngle>,
    edit_spec: &serde_json::Value,
    clip_dur_s: f64,
) {
    if is_gaming_composition_active(edit_spec) {
        return;
    }
    let crop = edit_spec
        .get("crop_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if crop != "gaming" || clip_dur_s < 0.1 {
        return;
    }
    // Angle non-split di gaming → paksa panel bawah default (Live juga memaksa split).
    for a in angles.iter_mut() {
        if a.split.is_none() {
            a.split = Some((0.5, 0.55, a.zoom.max(1.12)));
        }
    }
    // Celah waktu tanpa angle → default split full (0.5 / 0.36 + game 0.55).
    let mut covered: Vec<(f64, f64)> = angles
        .iter()
        .filter(|a| a.split.is_some())
        .map(|a| (a.start_s.max(0.0), a.end_s.min(clip_dur_s)))
        .filter(|(a, b)| b - a > 0.05)
        .collect();
    covered.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut gaps: Vec<(f64, f64)> = Vec::new();
    let mut cursor = 0.0;
    for (a, b) in covered {
        if a > cursor + 0.05 {
            gaps.push((cursor, a.min(clip_dur_s)));
        }
        cursor = cursor.max(b);
    }
    if cursor < clip_dur_s - 0.05 {
        gaps.push((cursor, clip_dur_s));
    }
    for (gs, ge) in gaps {
        if ge - gs < 0.05 {
            continue;
        }
        angles.push(ManualAngle {
            start_s: gs,
            end_s: ge,
            x: 0.5,
            y: 0.36,
            zoom: 1.9,
            split: Some((0.5, 0.55, 1.12)),
        });
    }
    angles.sort_by(|p, q| p.start_s.partial_cmp(&q.start_s).unwrap_or(std::cmp::Ordering::Equal));
}

/// Baca `edit_spec.gaming_layout` ke opsi split FFmpeg — hanya bila crop_mode = gaming.
fn apply_gaming_layout(opts: &mut MotionRenderOptions<'_>, edit_spec: &serde_json::Value) {
    let crop = edit_spec.get("crop_mode").and_then(|v| v.as_str()).unwrap_or("");
    if crop != "gaming" {
        return;
    }
    let Some(gl) = edit_spec.get("gaming_layout") else {
        opts.split_face_frac = Some(0.38);
        opts.split_face_first = true;
        return;
    };
    opts.split_face_frac = gl
        .get("face_frac")
        .and_then(|v| v.as_f64())
        .map(|f| f.clamp(0.22, 0.55));
    let pos = gl.get("position").and_then(|v| v.as_str()).unwrap_or("top");
    let swap = gl.get("swap").and_then(|v| v.as_bool()).unwrap_or(false);
    opts.split_horizontal = matches!(pos, "left" | "right");
    let face_first = match pos {
        "bottom" | "right" => false,
        _ => true,
    };
    opts.split_face_first = if swap { !face_first } else { face_first };
}

/// Naikkan bila logika bake berubah tanpa ubah CARGO_PKG_VERSION (invalidasi cache preview).
/// v13: Hook mandiri seperti Close — cold_open enabled selalu di-prepend.
/// v16: Kinetik Grid 1 (klasik) vs Grid 2 (flash pada pergantian pembicara).
const PREVIEW_TEXT_FIX_REV: &str = "podcast-kinetik-grid-v1-v2-v45";

/// Hash FNV-1a 128-bit deterministik lintas build/versi Rust (pengganti DefaultHasher).
fn deterministic_hash_hex(chunks: &[&[u8]]) -> String {
    const FNV_OFFSET_1: u64 = 0xcbf29ce484222325;
    const FNV_PRIME_1: u64 = 0x100000001b3;
    const FNV_OFFSET_2: u64 = 0xaf63bd4c8601b7df;
    const FNV_PRIME_2: u64 = 0x100000001b5;
    let mut h1 = FNV_OFFSET_1;
    let mut h2 = FNV_OFFSET_2;
    for chunk in chunks {
        for &b in *chunk {
            h1 ^= b as u64;
            h1 = h1.wrapping_mul(FNV_PRIME_1);
            h2 ^= (b as u64).wrapping_add(0x9e);
            h2 = h2.wrapping_mul(FNV_PRIME_2);
        }
        // pemisah chunk agar ["ab","c"] != ["a","bc"]
        h1 ^= 0xff;
        h1 = h1.wrapping_mul(FNV_PRIME_1);
        h2 ^= 0x5a;
        h2 = h2.wrapping_mul(FNV_PRIME_2);
    }
    format!("{h1:016x}{h2:016x}")
}

/// Sidik jari input preview penuh. Versi crate ikut agar preview lama tidak dipakai setelah kode render berubah.
fn preview_cache_key(
    start_s: f64,
    end_s: f64,
    edit_spec: &serde_json::Value,
    motion_spec: &serde_json::Value,
    with_captions: bool,
) -> String {
    let mut spec = edit_spec.clone();
    if let Some(o) = spec.as_object_mut() {
        o.remove("editor_mode");
    }
    let meta = format!("{start_s:.3}|{end_s:.3}|{with_captions}");
    let spec_s = spec.to_string();
    let motion_s = motion_spec.to_string();
    deterministic_hash_hex(&[
        env!("CARGO_PKG_VERSION").as_bytes(),
        PREVIEW_TEXT_FIX_REV.as_bytes(),
        meta.as_bytes(),
        spec_s.as_bytes(),
        motion_s.as_bytes(),
    ])
}

/// Ganti `dst` dengan `tmp`. Di Windows rename bisa gagal sesaat saat file sedang dibaca (streaming preview).
async fn replace_file(tmp: &Path, dst: &Path) -> Result<(), CoreError> {
    let mut last = None;
    for _ in 0..10 {
        match tokio::fs::rename(tmp, dst).await {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
    let _ = tokio::fs::remove_file(tmp).await;
    Err(CoreError::ExternalService(format!(
        "Gagal mengganti {}: {}",
        dst.display(),
        last.map(|e| e.to_string()).unwrap_or_default()
    )))
}

/// Satu render preview per klip pada satu waktu: render paralel klip yang sama menulis file
/// sementara yang sama (rename gagal) dan saling berebut GPU.
fn preview_lock(clip_id: Uuid) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static LOCKS: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<Uuid, std::sync::Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::LazyLock::new(Default::default);
    LOCKS.lock().unwrap().entry(clip_id).or_default().clone()
}

struct PreviewCancelState {
    epoch: std::sync::atomic::AtomicU64,
    notify: tokio::sync::Notify,
}

fn preview_cancel_state(clip_id: Uuid) -> std::sync::Arc<PreviewCancelState> {
    static MAP: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<Uuid, std::sync::Arc<PreviewCancelState>>>,
    > = std::sync::LazyLock::new(Default::default);
    MAP.lock()
        .unwrap()
        .entry(clip_id)
        .or_insert_with(|| {
            std::sync::Arc::new(PreviewCancelState {
                epoch: std::sync::atomic::AtomicU64::new(0),
                notify: tokio::sync::Notify::new(),
            })
        })
        .clone()
}

/// Batalkan preview FFmpeg yang menunggu / sedang berjalan untuk klip ini.
/// Render yang sedang di FFmpeg akan berhenti di titik cek berikutnya (dan pelepasan lock).
pub fn cancel_preview_render(clip_id: Uuid) -> u64 {
    let st = preview_cancel_state(clip_id);
    let v = st
        .epoch
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        + 1;
    st.notify.notify_waiters();
    v
}

fn ensure_preview_not_cancelled(
    st: &PreviewCancelState,
    epoch: u64,
    clip_id: Uuid,
) -> Result<(), CoreError> {
    if st.epoch.load(std::sync::atomic::Ordering::SeqCst) != epoch {
        Err(CoreError::Cancelled(format!(
            "preview render cancelled for {clip_id}"
        )))
    } else {
        Ok(())
    }
}

fn export_cancel_state(clip_id: Uuid) -> std::sync::Arc<PreviewCancelState> {
    static MAP: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<Uuid, std::sync::Arc<PreviewCancelState>>>,
    > = std::sync::LazyLock::new(Default::default);
    MAP.lock()
        .unwrap()
        .entry(clip_id)
        .or_insert_with(|| {
            std::sync::Arc::new(PreviewCancelState {
                epoch: std::sync::atomic::AtomicU64::new(0),
                notify: tokio::sync::Notify::new(),
            })
        })
        .clone()
}

/// Batalkan export final yang sedang berjalan untuk klip ini.
pub fn cancel_export_render(clip_id: Uuid) -> u64 {
    let st = export_cancel_state(clip_id);
    let v = st
        .epoch
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        + 1;
    st.notify.notify_waiters();
    v
}

fn ensure_export_not_cancelled(
    st: &PreviewCancelState,
    epoch: u64,
    clip_id: Uuid,
) -> Result<(), CoreError> {
    if st.epoch.load(std::sync::atomic::Ordering::SeqCst) != epoch {
        Err(CoreError::Cancelled(format!(
            "export render cancelled for {clip_id}"
        )))
    } else {
        Ok(())
    }
}

/// Validasi file MP4 hasil render sebelum dipublikasikan secara atomik.
async fn validate_rendered_video(path: &Path) -> Result<(), CoreError> {
    validate_rendered_video_with_audio(path, false).await
}

async fn validate_rendered_video_with_audio(path: &Path, expect_audio: bool) -> Result<(), CoreError> {
    let meta = tokio::fs::metadata(path).await.map_err(|e| {
        CoreError::ExternalService(format!("Output render tidak ditemukan ({}): {}", path.display(), e))
    })?;
    if meta.len() == 0 {
        return Err(CoreError::ExternalService(format!(
            "Output render kosong (0 bytes): {}",
            path.display()
        )));
    }
    let dur = FfmpegMedia::probe_duration(path).await.unwrap_or(0.0);
    if dur <= 0.1 {
        return Err(CoreError::ExternalService(format!(
            "Durasi output render tidak valid ({dur:.2}s): {}",
            path.display()
        )));
    }
    let (w, h) = FfmpegMedia::probe_dimensions(path).await.unwrap_or((0, 0));
    if w == 0 || h == 0 {
        return Err(CoreError::ExternalService(format!(
            "Stream video output render tidak valid ({w}x{h}): {}",
            path.display()
        )));
    }
    if expect_audio && !FfmpegMedia::probe_has_audio(path).await {
        return Err(CoreError::ExternalService(format!(
            "Stream audio hilang pada output render: {}",
            path.display()
        )));
    }
    Ok(())
}

/// Teks motion buatan AI disalin dari transkrip saat plan dibuat; koreksi kata transkrip
/// (`(kata asli, kata baru)`) diterapkan ke field teksnya saat render agar ikut terbarui.
fn apply_phrase_fixes(s: &str, phrase_fixes: &[(String, String)]) -> String {
    if phrase_fixes.is_empty() || s.is_empty() {
        return s.to_string();
    }
    let mut out = s.to_string();
    for (from, to) in phrase_fixes {
        if from.is_empty() {
            continue;
        }
        let lower_out = out.to_lowercase();
        let lower_from = from.to_lowercase();
        if let Some(pos) = lower_out.find(&lower_from) {
            let matched = &out[pos..pos + from.len()];
            let letters: Vec<char> = matched.chars().filter(|c| c.is_alphabetic()).collect();
            let formatted = if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
                to.to_uppercase()
            } else if matched.chars().next().is_some_and(char::is_uppercase)
                && !to.chars().any(char::is_uppercase)
            {
                let mut cs = to.chars();
                match cs.next() {
                    Some(f) => format!("{}{}", f.to_uppercase(), cs.as_str()),
                    None => to.clone(),
                }
            } else {
                to.clone()
            };
            let mut rebuilt = String::with_capacity(out.len() + formatted.len());
            rebuilt.push_str(&out[..pos]);
            rebuilt.push_str(&formatted);
            rebuilt.push_str(&out[pos + from.len()..]);
            out = rebuilt;
        }
    }
    out
}

#[allow(dead_code)]
fn apply_word_fixes(v: &mut serde_json::Value, fixes: &[(String, String)]) {
    apply_word_and_phrase_fixes(v, fixes, &[]);
}

fn apply_word_and_phrase_fixes(
    v: &mut serde_json::Value,
    fixes: &[(String, String)],
    phrase_fixes: &[(String, String)],
) {
    const TEXT_KEYS: &[&str] = &[
        "text",
        "headline",
        "emphasis_words",
        "items",
        "label",
        "title",
        "hook_title",
        "caption",
        "subtitle",
        "phrase",
        "words",
    ];
    match v {
        serde_json::Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                match x {
                    serde_json::Value::String(s) if TEXT_KEYS.contains(&k.as_str()) => {
                        let phased = apply_phrase_fixes(s, phrase_fixes);
                        *s = fix_words(&phased, fixes);
                    }
                    serde_json::Value::Array(a) if TEXT_KEYS.contains(&k.as_str()) => {
                        let mut only_strings = !a.is_empty();
                        for e in a.iter_mut() {
                            match e {
                                serde_json::Value::String(s) => {
                                    let phased = apply_phrase_fixes(s, phrase_fixes);
                                    *s = fix_words(&phased, fixes);
                                }
                                other => {
                                    only_strings = false;
                                    apply_word_and_phrase_fixes(other, fixes, phrase_fixes);
                                }
                            }
                        }
                        if only_strings {
                            a.retain(|e| {
                                e.as_str().map(|s| !s.trim().is_empty()).unwrap_or(true)
                            });
                        }
                    }
                    other => apply_word_and_phrase_fixes(other, fixes, phrase_fixes),
                }
            }
        }
        serde_json::Value::Array(a) => a
            .iter_mut()
            .for_each(|x| apply_word_and_phrase_fixes(x, fixes, phrase_fixes)),
        _ => {}
    }
}

fn fix_words(s: &str, fixes: &[(String, String)]) -> String {
    fn flush(word: &mut String, out: &mut String, fixes: &[(String, String)]) -> bool {
        if word.is_empty() {
            return false;
        }
        let lower = word.to_lowercase();
        let removed = match fixes.iter().find(|(from, _)| from.to_lowercase() == lower) {
            Some((_, to)) if to.is_empty() => true,
            Some((_, to)) => {
                let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
                if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
                    out.push_str(&to.to_uppercase());
                } else if word.chars().next().is_some_and(char::is_uppercase)
                    && !to.chars().any(char::is_uppercase)
                {
                    let mut cs = to.chars();
                    if let Some(f) = cs.next() {
                        out.extend(f.to_uppercase());
                        out.push_str(cs.as_str());
                    }
                } else {
                    out.push_str(to);
                }
                false
            }
            None => {
                out.push_str(word);
                false
            }
        };
        word.clear();
        removed
    }
    let (mut out, mut word, mut escaped) = (String::with_capacity(s.len()), String::new(), false);
    let mut skip_next_space = false;
    for c in s.chars() {
        if !escaped && (c.is_alphanumeric() || c == '_') {
            word.push(c);
            continue;
        }
        let removed = flush(&mut word, &mut out, fixes);
        if removed && (c == ' ' || c == '\t') {
            // Buang spasi setelah kata yang dihapus ("KALIMAT SAD" → "KALIMASADA ").
            skip_next_space = false;
            continue;
        }
        if skip_next_space && (c == ' ' || c == '\t') {
            skip_next_space = false;
            continue;
        }
        skip_next_space = false;
        out.push(c);
        // `\N` (baris baru ASS): huruf setelah backslash bukan bagian kata
        escaped = c == '\\' && !escaped;
    }
    let _ = flush(&mut word, &mut out, fixes);
    // Rapikan spasi ganda sisa hapus kata (hook_title, dll.).
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod word_fix_tests {
    use super::*;

    #[test]
    fn fixes_motion_texts_keeping_case() {
        let fixes = vec![("majemok".to_string(), "majemuk".to_string())];
        let mut spec = serde_json::json!({ "beats": [{
            "camera": "CAM_MAJEMOK",
            "content": { "headline": ["BUNGA MAJEMOK!"], "emphasis_words": ["majemok"] },
            "layers": [{ "text": "Bunga\\NMajemok", "label": "MAJEMOK" }]
        }]});
        apply_word_fixes(&mut spec, &fixes);
        let b = &spec["beats"][0];
        assert_eq!(b["camera"], "CAM_MAJEMOK");
        assert_eq!(b["content"]["headline"][0], "BUNGA MAJEMUK!");
        assert_eq!(b["content"]["emphasis_words"][0], "majemuk");
        assert_eq!(b["layers"][0]["text"], "Bunga\\NMajemuk");
        assert_eq!(b["layers"][0]["label"], "MAJEMUK");
    }

    #[test]
    fn fixes_hook_title_and_deletes_words() {
        let fixes = vec![
            ("kalimat".to_string(), "Kalimasada".to_string()),
            ("sad".to_string(), String::new()),
        ];
        let mut spec = serde_json::json!({
            "hook_title": { "text": "NAH INI BUAT KALIMAT SAD AJA NIH", "start_ms": 300, "end_ms": 2100 }
        });
        apply_word_fixes(&mut spec, &fixes);
        assert_eq!(
            spec["hook_title"]["text"],
            "NAH INI BUAT KALIMASADA AJA NIH"
        );
    }

    #[test]
    fn fixes_multiword_replacements_and_insertions_preserving_case() {
        let fixes = vec![
            ("tikto".to_string(), "Tik Tok".to_string()),
            ("noise".to_string(), String::new()),
        ];
        let phrases = vec![("orang baik".to_string(), "orang sangat baik".to_string())];
        let mut spec = serde_json::json!({
            "hook_title": { "text": "MAIN TIKTO BUAT ORANG BAIK", "start_ms": 0, "end_ms": 2000 },
            "emphasis_words": ["tikto", "noise"],
            "beats": [{
                "content": { "headline": ["ORANG BAIK ITU"] },
                "layers": [{ "title": "Main tikto yuk" }]
            }]
        });
        apply_word_and_phrase_fixes(&mut spec, &fixes, &phrases);
        assert_eq!(spec["hook_title"]["text"], "MAIN TIK TOK BUAT ORANG SANGAT BAIK");
        assert_eq!(spec["beats"][0]["content"]["headline"][0], "ORANG SANGAT BAIK ITU");
        assert_eq!(spec["beats"][0]["layers"][0]["title"], "Main Tik Tok yuk");
        assert_eq!(spec["emphasis_words"], serde_json::json!(["Tik Tok"]));
    }
}

#[cfg(test)]
mod phase4_tests {
    use super::*;

    #[test]
    fn preview_cache_key_is_deterministic_and_invalidates_dependencies() {
        let edit1 = serde_json::json!({ "crop_mode": "blur_fill", "editor_mode": "live" });
        let edit2 = serde_json::json!({ "crop_mode": "blur_fill", "editor_mode": "bake" });
        let edit3 = serde_json::json!({ "crop_mode": "crop", "editor_mode": "live" });
        let motion = serde_json::json!({ "beats": [] });

        let k1 = preview_cache_key(1.0, 10.0, &edit1, &motion, true);
        let k2 = preview_cache_key(1.0, 10.0, &edit2, &motion, true);
        let k3 = preview_cache_key(1.0, 10.0, &edit3, &motion, true);
        let k4 = preview_cache_key(1.5, 10.0, &edit1, &motion, true);
        let k5 = preview_cache_key(1.0, 10.0, &edit1, &motion, false);

        assert_eq!(k1.len(), 32);
        assert_eq!(k1, k2);
        assert_ne!(k1, k3);
        assert_ne!(k1, k4);
        assert_ne!(k1, k5);
    }

    #[test]
    fn base_preview_cache_key_ignores_text_only_keys() {
        let edit1 = serde_json::json!({ "crop_mode": "blur_fill", "captions": { "preset": "a" } });
        let edit2 = serde_json::json!({ "crop_mode": "blur_fill", "captions": { "preset": "b" } });
        let motion = serde_json::json!({});
        assert_eq!(
            base_preview_cache_key(0.0, 12.0, &edit1, &motion),
            base_preview_cache_key(0.0, 12.0, &edit2, &motion)
        );
    }

    #[test]
    fn export_cancel_epoch_advances_and_rejects_stale_run() {
        let cid = Uuid::new_v4();
        let st = export_cancel_state(cid);
        let e0 = st.epoch.load(std::sync::atomic::Ordering::SeqCst);
        assert!(ensure_export_not_cancelled(&st, e0, cid).is_ok());
        let e1 = cancel_export_render(cid);
        assert!(e1 > e0);
        assert!(matches!(
            ensure_export_not_cancelled(&st, e0, cid),
            Err(CoreError::Cancelled(_))
        ));
    }

    #[tokio::test]
    async fn validate_rendered_video_rejects_missing_and_empty_files() {
        let tmp = std::env::temp_dir().join(format!("clipforge_val_{}.mp4", Uuid::new_v4()));
        assert!(validate_rendered_video(&tmp).await.is_err());
        tokio::fs::write(&tmp, &[]).await.unwrap();
        let res = validate_rendered_video(&tmp).await;
        let _ = tokio::fs::remove_file(&tmp).await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn validate_rendered_video_rejects_corrupt_bytes_without_clobbering() {
        let dir = std::env::temp_dir().join(format!("clipforge_corrupt_{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let corrupt_tmp = dir.join("out.tmp.mp4");
        let existing_good = dir.join("out.mp4");
        tokio::fs::write(&existing_good, b"existing-valid-sentinel")
            .await
            .unwrap();
        tokio::fs::write(&corrupt_tmp, b"not-a-valid-mp4-container")
            .await
            .unwrap();
        let res = validate_rendered_video(&corrupt_tmp).await;
        assert!(res.is_err(), "corrupt tmp mp4 must be rejected by ffprobe");
        let preserved = tokio::fs::read(&existing_good).await.unwrap();
        assert_eq!(preserved, b"existing-valid-sentinel");
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn validate_rendered_video_with_audio_rejects_silent_mp4_when_audio_expected() {
        let dir = std::env::temp_dir().join(format!("clipforge_audio_val_{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let silent = dir.join("silent.mp4");
        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-nostdin", "-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "color=c=black:s=320x240:d=0.4:r=25",
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-an",
        ])
        .arg(&silent);
        let (ok, err) = clipforge_media::run_ffmpeg_tracked(cmd, 0.4, None).await.unwrap();
        assert!(ok, "silent mp4 gen failed: {err}");

        assert!(validate_rendered_video_with_audio(&silent, false).await.is_ok());
        assert!(validate_rendered_video_with_audio(&silent, true).await.is_err());
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}

/// Bagian edit_spec yang hanya memengaruhi teks ASS; tidak ikut kunci video dasar (tanpa teks).
const TEXT_ONLY_SPEC_KEYS: &[&str] = &[
    "text_layout", "captions", "show_captions", "caption_style", "show_headline", "hook_template",
    "font", "weight", "align", "case", "resolution",
];

fn base_preview_cache_key(start_s: f64, end_s: f64, edit_spec: &serde_json::Value, motion_spec: &serde_json::Value) -> String {
    let mut spec = edit_spec.clone();
    if let Some(o) = spec.as_object_mut() {
        for k in TEXT_ONLY_SPEC_KEYS {
            o.remove(*k);
        }
    }
    preview_cache_key(start_s, end_s, &spec, motion_spec, false)
}

/// Mode crop yang dipaksa gaya klip (`clip_style.camera.framing`), bila ada.
fn style_framing(motion_spec: &serde_json::Value) -> Option<&'static str> {
    match motion_spec.pointer("/clip_style/camera/framing")?.as_str()? {
        "letterbox" => Some("black"),
        "frame_3x4" => Some("frame_3x4"),
        "card_inset" => Some("card_inset"),
        "card_16x9" => Some("card_16x9"),
        // Pakai "crop" (bukan alias "center") agar Flutter tab Format & BaseFill konsisten.
        "crop" => Some("crop"),
        "blur_fill" => Some("blur_fill"),
        _ => None,
    }
}

/// Resolusi crop: gaming tetap dari edit; framing template `crop`/`frame_3x4`/`card_inset`/`card_16x9` menang atas
/// blur letterbox Studio (Cut Teks / Poins / Word Stack). Selain itu edit_spec menang.
fn resolve_crop_mode(edit_spec: &serde_json::Value, motion_spec: &serde_json::Value) -> String {
    let edit = edit_spec
        .get("crop_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if edit == "gaming" {
        return "gaming".into();
    }
    if let Some(sf) = style_framing(motion_spec) {
        let force = matches!(sf, "crop" | "frame_3x4" | "center" | "card_inset" | "card_16x9");
        let edit_is_blur = matches!(edit, "" | "blur_fill" | "blur" | "blur_bg" | "auto_frame");
        if force || edit_is_blur || edit.is_empty() {
            return sf.into();
        }
    }
    if !edit.is_empty() {
        return edit.into();
    }
    "blur_fill".into()
}

/// Resolusi mode framing final saat export agar selalu identik dengan Preview.
/// Mode yang dipaksa gaya (`card_inset`, `frame_3x4`, `crop`, `center`) atau `gaming`
/// TIDAK boleh ditimpa oleh sisa `edit_spec.background_mode` (mis. `"crop"` dari gaya sebelumnya).
fn resolve_export_background_mode<'a>(
    raw_edit_spec: &'a serde_json::Value,
    motion_spec: &serde_json::Value,
    crop_mode: &'a str,
) -> &'a str {
    let style_forces_framing = style_framing(motion_spec)
        .is_some_and(|sf| matches!(sf, "crop" | "frame_3x4" | "center" | "card_inset" | "card_16x9"));
    if crop_mode == "gaming"
        || matches!(crop_mode, "card_inset" | "card_16x9" | "frame_3x4")
        || style_forces_framing
    {
        crop_mode
    } else {
        raw_edit_spec
            .get("background_mode")
            .and_then(|v| v.as_str())
            .filter(|m| !m.is_empty() && *m != "blur_bg" && *m != "blur_fill" && *m != "auto_frame")
            .unwrap_or(crop_mode)
    }
}

#[cfg(test)]
mod export_framing_parity_tests {
    use super::*;

    #[test]
    fn export_preserves_card_inset_and_frame_3x4_over_stale_background_mode() {
        let edit = serde_json::json!({
            "crop_mode": "crop",
            "background_mode": "crop"
        });
        let malaka = serde_json::json!({
            "clip_style": { "id": "malaka_editorial_card", "camera": { "framing": "card_inset" } }
        });
        let crop_mode = resolve_crop_mode(&edit, &malaka);
        assert_eq!(crop_mode, "card_inset");
        assert_eq!(
            resolve_export_background_mode(&edit, &malaka, &crop_mode),
            "card_inset"
        );

        let quote = serde_json::json!({
            "clip_style": { "id": "quote_serif_kinetic_card", "camera": { "framing": "frame_3x4" } }
        });
        let crop_q = resolve_crop_mode(&edit, &quote);
        assert_eq!(crop_q, "frame_3x4");
        assert_eq!(
            resolve_export_background_mode(&edit, &quote, &crop_q),
            "frame_3x4"
        );
    }
}

/// Resolusi canvas export dari `edit_spec.aspect_ratio` + `edit_spec.resolution`.
/// Default 1080p (1080×1920 untuk 9:16) — cocok TikTok/Reels.
fn export_target_dims(edit_spec: &serde_json::Value) -> (u32, u32) {
    let aspect = edit_spec
        .get("aspect_ratio")
        .and_then(|v| v.as_str())
        .unwrap_or("9:16");
    let (base_w, base_h) = match aspect {
        "1:1" | "1_1" | "square" => (1080u32, 1080u32),
        "16:9" | "16_9" | "landscape" => (1920, 1080),
        _ => (1080, 1920),
    };
    let resolution = edit_spec
        .get("resolution")
        .and_then(|v| v.as_str())
        .unwrap_or("1080p");
    let mul = match resolution {
        "720p" | "720" => 2u32,   // → *2/3
        "4K" | "4k" | "2160p" => 6, // → *2
        _ => 3,                     // 1080p → *1
    };
    let div = 3u32;
    let even = |n: u32| (n / 2) * 2;
    (even(base_w * mul / div), even(base_h * mul / div))
}

/// Jenis hasil export: dengan motion graphics AI, atau video biasa (caption, hook, efek timeline saja).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderVariant {
    Motion,
    Plain,
}

impl RenderVariant {
    pub fn parse(s: &str) -> Self {
        match s {
            "plain" | "biasa" | "normal" => Self::Plain,
            _ => Self::Motion,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Motion => "motion",
            Self::Plain => "plain",
        }
    }

    /// Nama file render di folder `renders/`.
    pub fn file_name(self, clip_id: Uuid) -> String {
        match self {
            Self::Motion => format!("{clip_id}.mp4"),
            Self::Plain => format!("{clip_id}_plain.mp4"),
        }
    }
}

/// Tahap render preview/export yang dilaporkan ke pemanggil (mis. UI progres).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewStage {
    /// Antre menunggu lock klip atau slot encoder FFmpeg (`queue_position`).
    WaitingForResource(usize),
    /// Analisis wajah, ASS, scene motion.
    Prepare,
    /// Encode FFmpeg; fraksi 0..1 nyata dari `-progress`.
    Render,
    /// Person-matte + composite caption/media behind (setelah encode).
    Behind,
    /// Validasi stream output & publikasi atomik.
    Finalizing,
}

use clipforge_queue::JobQueue;

use clipforge_scoring::{
    CandidateWindow, ExistingClipRef, MediaFacts, NicheProfile, adaptive_min_gap_s,
    apply_climax_boost, apply_finishing_margins, build_windows, clip_fingerprint,
    compute_composite_score_advanced, compute_percentile_ranks, estimate_conversation_interest,
    filter_non_duplicate_candidates, nearest_window_text, select_diverse_shortlist,
    select_incremental_clips, window_text,
};

use sqlx::Row;

use std::path::{Path, PathBuf};
mod ingest;

use tokio::process::Command;
use tracing::{error, info, warn};

use uuid::Uuid;



pub struct PipelineOrchestrator {

    pool: DbPool,

    config: AppConfig,

}



impl PipelineOrchestrator {

    pub fn new(pool: DbPool, config: AppConfig) -> Self {

        Self { pool, config }

    }



    pub async fn log_step(

        &self,

        job_id: Option<Uuid>,

        stage: &str,

        progress: f32,

        stage_label: &str,

        log_message: &str,

    ) {

        info!("[{}] {} ({:.0}%): {}", stage, stage_label, progress * 100.0, log_message);

        if let Some(jid) = job_id {

            let _ = JobQueue::update_progress(

                &self.pool,

                jid,

                stage,

                progress,

                stage_label,

                Some(log_message),

            )

            .await;

        }

    }



    /// Tahap 1: Ingest (FR-01, FR-02, FR-03, FR-41)

    pub async fn process_ingest(&self, source_id: Uuid, job_id: Option<Uuid>) -> Result<(), CoreError> {

        let res = self.process_ingest_internal(source_id, job_id).await;

        if let Err(ref e) = res {

            error!("Pipeline process_ingest failed for source {}: {}", source_id, e);

            let _ = sqlx::query("UPDATE sources SET status = 'failed' WHERE id = $1")

                .bind(source_id)

                .execute(&self.pool)

                .await;

        }

        res

    }



    async fn process_ingest_internal(&self, source_id: Uuid, job_id: Option<Uuid>) -> Result<(), CoreError> {

        info!("Starting ingest for source {}", source_id);



        let row = sqlx::query("SELECT path, options FROM sources WHERE id = $1")

            .bind(source_id)

            .fetch_one(&self.pool)

            .await

            .map_err(|e| CoreError::ExternalService(format!("Failed to fetch source: {}", e)))?;



        let input_path_str: String = row.get("path");

        let is_url = input_path_str.starts_with("http://") || input_path_str.starts_with("https://");



        let downloads_dir = self.config.work_dir.join("downloads");

        tokio::fs::create_dir_all(&downloads_dir).await?;



        self.log_step(

            job_id,

            "ingest",

            0.02,

            "Memulai Proses Video",

            if is_url {

                "Memeriksa tautan dan mengunduh video via yt-dlp..."

            } else {

                "Memuat file video lokal dari disk..."

            },

        ).await;



        let input_path = if is_url {
            self.download_online_video(&input_path_str, &downloads_dir, source_id, job_id).await?
        } else {

            let p = PathBuf::from(&input_path_str);

            if !p.exists() {

                return Err(CoreError::NotFound(format!(

                    "Source file not found at: {:?}",

                    p

                )));

            }

            p

        };



        // PRD P7 & P1: Validasi berkas unduhan/lokal: harus ada, ukuran > 1024 byte, dan lolos ffprobe

        let file_meta = tokio::fs::metadata(&input_path).await.map_err(|e| {

            CoreError::Validation(format!("Berkas video tidak dapat dibaca: {}", e))

        })?;

        if file_meta.len() < 1024 {

            return Err(CoreError::Validation(

                "Berkas video unduhan rusak atau terlalu kecil (< 1 KB)".into(),

            ));

        }



        let probed_duration = FfmpegMedia::probe_duration(&input_path).await?;

        if probed_duration <= 0.0 {

            return Err(CoreError::Validation(

                "Durasi video tidak valid atau 0 detik (gagal probe ffprobe)".into(),

            ));

        }



        let proxies_dir = self.config.work_dir.join("proxies");

        tokio::fs::create_dir_all(&proxies_dir).await?;



        let audio_proxy = proxies_dir.join(format!("{}_audio.wav", source_id));

        let video_proxy = proxies_dir.join(format!("{}_preview.mp4", source_id));



        self.build_audio_proxy(&input_path, &audio_proxy, job_id).await?;

        sqlx::query(
            r#"
            UPDATE sources
            SET path = $1,
                proxy_audio_path = $2,
                proxy_video_path = NULL,
                duration_s = $3::numeric,
                status = 'analyzing'
            WHERE id = $4
            "#,
        )
        .bind(input_path.to_string_lossy().to_string())
        .bind(audio_proxy.to_string_lossy().to_string())
        .bind(probed_duration)
        .bind(source_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to update source proxies: {}", e)))?;

        self.log_step(
            job_id,
            "ingest",
            0.50,
            "Audio Siap",
            &format!(
                "Audio 16 kHz siap (durasi video: {:.1}s). Transkripsi dimulai; proxy pratinjau 720p dibuat paralel.",
                probed_duration
            ),
        ).await;

        info!("Ingest completed for source {}. Starting transcribe & analyze...", source_id);

        // Whisper hanya butuh audio, jadi proxy pratinjau (dipakai preview render) dibuat bersamaan.
        let preview = async {
            match self.build_video_proxy(&input_path, &video_proxy, probed_duration).await {
                Ok(()) => {
                    let _ = sqlx::query("UPDATE sources SET proxy_video_path = $1 WHERE id = $2")
                        .bind(video_proxy.to_string_lossy().to_string())
                        .bind(source_id)
                        .execute(&self.pool)
                        .await;
                }
                Err(e) => warn!("Proxy pratinjau gagal dibuat, preview memakai video asli: {}", e),
            }
        };
        let (_, analyzed) = tokio::join!(preview, self.process_transcribe_and_analyze(source_id, &audio_proxy, job_id));
        analyzed?;



        Ok(())

    }



    /// Experimental additive AI Director V2 selector for Gaming only (`CLIPFORGE_FLAG_AI_DIRECTOR_V2=true`).
    /// Returns `None` on empty/error so the caller falls back cleanly to V1.
    #[allow(clippy::too_many_arguments)]
    async fn try_run_v2_gaming_selection(
        &self,
        main_job_id: Option<Uuid>,
        llm: &OllamaLlm,
        brief: &Brief,
        all_words: &[TranscriptWord],
        rms_profile: &[f32],
        duration_s: f64,
        min_duration: f64,
        max_duration: f64,
        needed_count: usize,
        provenance_out: &mut Vec<((f64, f64), serde_json::Value)>,
    ) -> Option<Vec<CandidateWindow>> {
        let cfg = clipforge_scoring::event_selector::EventSelectorConfig::for_preset(
            min_duration,
            max_duration,
        );
        let (mut v2_cands, rej_build) =
            clipforge_scoring::event_selector::build_v2_candidates(rms_profile, duration_s, &cfg);
        if v2_cands.is_empty() {
            warn!(
                "AI Director V2 returned 0 Gaming candidates (rejected={}); falling back to V1",
                rej_build.len()
            );
            return None;
        }

        let goal_multiplier = match brief.video_goal {
            Goal::Viral => 1.25,
            Goal::BestHighlights => 1.15,
            Goal::Entertainment => 1.10,
            Goal::Education => 1.05,
        };
        let brief_context = format!(
            "Niche: {}. Video Goal: {}. Target Audience: {}. Custom Prompt: {}",
            brief.niche.as_str(),
            brief.video_goal.as_str(),
            brief.target_audience,
            brief.custom_prompt
        );

        // Pengaman laptop 4 GB: urutkan menurut kekuatan sinyal audio, batasi evaluasi LLM maks 60 kandidat,
        // dan hentikan panggilan LLM setelah 3 kegagalan beruntun (circuit breaker).
        v2_cands.sort_by(|a, b| {
            b.normalized_signal_strength()
                .partial_cmp(&a.normalized_signal_strength())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        const MAX_V2_LLM_CANDIDATES: usize = 60;
        const MAX_CONSECUTIVE_LLM_FAILURES: usize = 3;
        let eval_limit = v2_cands.len().min(MAX_V2_LLM_CANDIDATES).max(1);
        let mut consecutive_llm_failures = 0usize;
        let mut circuit_broken = false;

        for (i, c) in v2_cands.iter_mut().enumerate() {
            let mut text = window_text(all_words, c.start_s, c.end_s);
            if text.trim().is_empty() {
                text = nearest_window_text(all_words, c.start_s, c.end_s, 12.0);
            }
            c.text = text;
            if circuit_broken || i >= MAX_V2_LLM_CANDIDATES {
                continue;
            }
            if i % 4 == 0 {
                self.set_progress(
                    main_job_id,
                    "analyze",
                    0.40 + 0.35 * (i as f32 / eval_limit as f32),
                    &format!("Evaluasi kandidat V2 {}/{}...", i + 1, eval_limit),
                )
                .await;
            }
            if !c.text.trim().is_empty() {
                match llm
                    .evaluate_window_text(&c.text, &brief_context, brief.language.as_str())
                    .await
                {
                    Ok(eval) => {
                        consecutive_llm_failures = 0;
                        c.text_hook = Some(eval.composite_text_hook_with_goal(goal_multiplier));
                    }
                    Err(e) => {
                        consecutive_llm_failures += 1;
                        warn!(
                            "V2 evaluate_window_text gagal ({}/{}): {}",
                            consecutive_llm_failures, MAX_CONSECUTIVE_LLM_FAILURES, e
                        );
                        if consecutive_llm_failures >= MAX_CONSECUTIVE_LLM_FAILURES {
                            warn!(
                                "V2 LLM circuit breaker aktif setelah {} kegagalan beruntun; lanjut tanpa text_hook untuk sisa kandidat",
                                MAX_CONSECUTIVE_LLM_FAILURES
                            );
                            circuit_broken = true;
                        }
                    }
                }
            }
        }

        let res = clipforge_scoring::event_selector::select_v2_final_clips(
            v2_cands,
            duration_s,
            needed_count,
            &cfg,
            0.40,
        );
        if res.selected.is_empty() {
            warn!(
                "AI Director V2 final selection returned 0 clips (rejected={}); falling back to V1",
                res.rejected.len()
            );
            return None;
        }

        let texts: Vec<&str> = res.selected.iter().map(|c| c.text.as_str()).collect();
        let recommended_cap = (needed_count / 2).max(4);
        let tiered = clipforge_scoring::event_selector::assign_v2_tiers(&texts, recommended_cap);

        info!(
            "AI Director V2 Gaming active: selected={} rejected={} spike_override={} pairs>30%={} rec_cap={}",
            res.selected.len(),
            res.rejected.len(),
            cfg.use_core_peak_spike_override,
            res.metrics.pairs_over_30pct,
            recommended_cap
        );

        let mut out = Vec::with_capacity(res.selected.len());
        for t in tiered {
            let c = &res.selected[t.clip_index];
            let effective_score =
                clipforge_scoring::event_selector::effective_tier_score(c.final_score, t.tier);
            provenance_out.push((
                (c.start_s, c.end_s),
                serde_json::json!({
                    "selector_version": "v2_phase2a_exp",
                    "spike_override": cfg.use_core_peak_spike_override,
                    "event_core_id": c.core.id,
                    "core_start_s": c.core.core_start_s,
                    "core_end_s": c.core.core_end_s,
                    "peak_s": c.core.peak_s,
                    "trimmed_for_overlap": c.trimmed_for_overlap,
                    "normalized_signal_strength": c.normalized_signal_strength(),
                    "tier": t.tier.as_str(),
                    "suspected_non_gameplay": t.promo.suspected_non_gameplay,
                    "promo_score": t.promo.promo_score,
                    "promo_matches": t.promo.matched_phrases,
                }),
            ));
            out.push(CandidateWindow {
                start_s: c.start_s,
                end_s: c.end_s,
                signals: ClipSignals {
                    audio_energy: Some(c.audio_energy),
                    scene_motion: None,
                    audio_event: None,
                    visual_epic: None,
                    text_hook: c.text_hook,
                    speech_density: Some(c.speech_density),
                    energy_spike: Some(c.energy_spike),
                },
                score: effective_score,
                reason: format!("v2_event_core:{}", c.core.id),
                text: c.text.clone(),
            });
        }

        // Backfill jika jumlah klip V2 belum memenuhi target (mis. 50 klip pada video panjang)
        // dengan tetap menjaga batas overlap <= max_output_overlap_ratio dan menandai sebagai Reserve.
        if out.len() < needed_count && duration_s >= min_duration {
            let max_rms = rms_profile.iter().copied().fold(0.0001f32, f32::max);
            let target_dur = ((min_duration + max_duration) * 0.5).clamp(min_duration, max_duration);
            let step = (target_dur * (1.0 - cfg.max_output_overlap_ratio) + 0.5)
                .max(12.0)
                .min(target_dur);
            let mut pool: Vec<(f64, f64, f32, f32, f32, String)> = Vec::new();
            let mut t = 0.0;
            while t + min_duration <= duration_s + 1e-6 {
                let ws = t;
                let we = (t + target_dur).min(duration_s);
                if we - ws >= min_duration - 1e-6 {
                    let (ae, spike) = if !rms_profile.is_empty() {
                        let i0 = (ws as usize).min(rms_profile.len().saturating_sub(1));
                        let i1 = (we.ceil() as usize).min(rms_profile.len()).max(i0 + 1);
                        let ae = (rms_profile[i0..i1].iter().sum::<f32>() / (i1 - i0) as f32 / max_rms)
                            .clamp(0.0, 1.0);
                        let l0 = i0.saturating_sub(20);
                        let l1 = (i1 + 20).min(rms_profile.len()).max(l0 + 1);
                        let lavg = rms_profile[l0..l1].iter().sum::<f32>() / (l1 - l0) as f32;
                        let spike = ((ae - (lavg / max_rms)).max(0.0) * 2.0).clamp(0.0, 1.0);
                        (ae, spike)
                    } else {
                        (0.4, 0.0)
                    };
                    let mut text = window_text(all_words, ws, we);
                    if text.trim().is_empty() {
                        text = nearest_window_text(all_words, ws, we, 12.0);
                    }
                    let raw = (0.55 * ae + 0.45 * spike).clamp(0.0, 1.0);
                    pool.push((ws, we, ae, spike, raw, text));
                }
                t += step;
            }
            pool.sort_by(|a, b| b.4.total_cmp(&a.4).then_with(|| a.0.total_cmp(&b.0)));

            for (ws, we, ae, spike, raw, text) in pool {
                if out.len() >= needed_count {
                    break;
                }
                let overlaps = out.iter().any(|existing| {
                    clipforge_scoring::event_selector::overlap_ratio(
                        existing.start_s,
                        existing.end_s,
                        ws,
                        we,
                    ) > cfg.max_output_overlap_ratio + 1e-9
                });
                if overlaps {
                    continue;
                }
                let promo = clipforge_scoring::event_selector::detect_suspected_non_gameplay(&text);
                let eff = clipforge_scoring::event_selector::effective_tier_score(
                    raw,
                    clipforge_scoring::event_selector::ClipTier::Reserve,
                );
                provenance_out.push((
                    (ws, we),
                    serde_json::json!({
                        "selector_version": "v2_phase2a_exp",
                        "backfill": true,
                        "tier": "reserve",
                        "suspected_non_gameplay": promo.suspected_non_gameplay,
                        "promo_score": promo.promo_score,
                        "promo_matches": promo.matched_phrases,
                    }),
                ));
                out.push(CandidateWindow {
                    start_s: ws,
                    end_s: we,
                    signals: ClipSignals {
                        audio_energy: Some(ae),
                        scene_motion: None,
                        audio_event: None,
                        visual_epic: None,
                        text_hook: None,
                        speech_density: None,
                        energy_spike: Some(spike),
                    },
                    score: eff,
                    reason: "v2_backfill_reserve".to_string(),
                    text,
                });
            }
        }
        Some(out)
    }

    /// Tahap 2: Transkripsi Whisper & Evaluasi Momen AI Sepanjang Video (PRD OPT-01 s/d OPT-13)

    pub async fn process_transcribe_and_analyze(

        &self,

        source_id: Uuid,

        audio_proxy: &Path,

        main_job_id: Option<Uuid>,

    ) -> Result<(), CoreError> {

        info!("Starting AI transcribe and analysis for source {}", source_id);



        let source_row = sqlx::query(

            "SELECT duration_s::float8 as duration_s, proxy_video_path, path, options FROM sources WHERE id = $1"

        )

        .bind(source_id)

        .fetch_one(&self.pool)

        .await

        .map_err(|e| CoreError::ExternalService(format!("Failed to fetch source: {}", e)))?;



        let duration_s: f64 = source_row.get::<Option<f64>, _>("duration_s").unwrap_or(0.0);

        if duration_s <= 0.0 {

            return Err(CoreError::Validation("Durasi video tidak valid atau 0 detik".into()));

        }



        let raw_options: serde_json::Value = source_row.get("options");

        let brief = Brief::from_options(&raw_options)?;



        let lang_label = match brief.language {

            clipforge_core::Lang::Auto => "deteksi otomatis",

            other => other.as_str(),

        };

        self.log_step(

            main_job_id,

            "transcribe",

            0.55,

            "Mentranskripsi Audio AI (Whisper)",

            &format!(

                "Faster-Whisper CUDA sedang mentranskripsi audio (bahasa: {})...",

                lang_label

            ),

        ).await;



        static SIDECAR_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
        let client = SIDECAR_CLIENT.get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(5))
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new())
        });

        let sidecar_url = format!("{}/v1/transcribe", self.config.sidecar_url.trim_end_matches('/'));



        // PRD P3: Bahasa Whisper dari Brief (kirim null jika auto-detect)

        let whisper_lang = match brief.language {

            clipforge_core::Lang::Auto => serde_json::Value::Null,

            other => serde_json::Value::String(other.as_str().to_string()),

        };



        // Panggil sidecar Whisper dengan token dari config (gunakan path absolut agar sidecar dengan CWD berbeda tetap menemukannya)
        let abs_audio_proxy = std::fs::canonicalize(&audio_proxy)
            .map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string())
            .unwrap_or_else(|_| {
                std::env::current_dir()
                    .map(|d| d.join(&audio_proxy).to_string_lossy().to_string())
                    .unwrap_or_else(|_| audio_proxy.to_string_lossy().to_string())
            });
        let transcribe_started_at = std::time::Instant::now();
        // Mode kedua: unggah audio proxy ke worker Colab (multipart);
        // mode lokal: path file seperti semula. Respons keduanya {job_id}.
        let transcribe_res: Result<serde_json::Value, String> = if self.config.remote_worker {
            let mut fields = vec![
                ("model".to_string(), "large-v3-turbo".to_string()),
                ("compute_type".to_string(), "float16".to_string()),
                ("word_timestamps".to_string(), "true".to_string()),
            ];
            if let Some(lang) = whisper_lang.as_str() {
                fields.push(("language".to_string(), lang.to_string()));
            }
            remote_worker::post_remote_file(
                client,
                &self.config,
                "transcribe",
                &audio_proxy,
                &fields,
                std::time::Duration::from_secs(1800),
            )
            .await
        } else {
            match client
                .post(&sidecar_url)
                .header("X-Sidecar-Token", &self.config.sidecar_token)
                .json(&serde_json::json!({
                    "audio_path": abs_audio_proxy,
                    "language": whisper_lang,
                    "model": "large-v3-turbo",
                    "compute_type": "int8",
                    "word_timestamps": true
                }))
                .send()
                .await
            {
                Err(e) => Err(e.to_string()),
                Ok(res) if !res.status().is_success() => {
                    let status = res.status();
                    let err_body = res.text().await.unwrap_or_default();
                    Err(format!("HTTP {status}: {err_body}"))
                }
                Ok(res) => res.json::<serde_json::Value>().await.map_err(|e| e.to_string()),
            }
        };

        let mut transcription_succeeded = false;
        let mut remote_fatal_err: Option<String> = None;

        match transcribe_res {
            Err(e) => {
                if self.config.remote_worker {
                    error!("Transkripsi worker Colab gagal: {}", e);
                    remote_fatal_err = Some(e);
                } else {
                    error!("Whisper sidecar request failed ({}): {}", sidecar_url, e);
                }
            }
            Ok(body) => {
                    if let Some(job_id) = body.get("job_id").and_then(|v| v.as_str()) {
                        info!("Whisper job started with id: {}", job_id);

                        let mut sidecar_guard = ingest::SidecarJobGuard::new(client.clone(), &self.config.sidecar_url, &self.config.sidecar_token, job_id);
                        if self.config.remote_worker {
                            // Job remote tidak dibatalkan lewat path lokal.
                            sidecar_guard.disarm();
                        }
                        let remote_token = if self.config.remote_worker {
                            match self.config.remote_sidecar_token() {
                                Ok(t) => Some(t.to_string()),
                                Err(e) => {
                                    remote_fatal_err = Some(e);
                                    None
                                }
                            }
                        } else {
                            None
                        };
                        let poll_every = tokio::time::Duration::from_millis(1500);
                        let max_attempts = ((duration_s * 2.0).max(1800.0) / 1.5) as u32;
                        let mut attempts = 0u32;
                        let mut consecutive_poll_errors = 0u32;
                        let mut last_logged_bucket = -1i32;

                        while attempts < max_attempts && remote_fatal_err.is_none() {
                            tokio::time::sleep(poll_every).await;
                            attempts += 1;

                            let check_url = if self.config.remote_worker {
                                remote_worker::remote_job_url(&self.config, job_id)
                            } else {
                                format!("{}/v1/jobs/{}", self.config.sidecar_url.trim_end_matches('/'), job_id)
                            };
                            let chk_req = if let Some(tok) = remote_token.as_deref() {
                                client
                                    .get(&check_url)
                                    .header("X-Sidecar-Token", tok)
                                    .bearer_auth(tok)
                            } else {
                                client
                                    .get(&check_url)
                                    .header("X-Sidecar-Token", &self.config.sidecar_token)
                            };
                            let chk_res = chk_req.send().await;

                            match chk_res {
                                Err(e) => {
                                    consecutive_poll_errors += 1;
                                    warn!("Whisper poll failed for job {} ({}x): {}", job_id, consecutive_poll_errors, e);
                                    if self.config.remote_worker && consecutive_poll_errors >= 10 {
                                        remote_fatal_err = Some(remote_worker::worker_unreachable(
                                            "polling status transkripsi",
                                            &e.to_string(),
                                        ));
                                        break;
                                    }
                                }
                                Ok(chk) => {
                                    let status_code = chk.status();
                                    if status_code == reqwest::StatusCode::NOT_FOUND {
                                        sidecar_guard.disarm();
                                        warn!("Whisper job {} not found on sidecar (404), aborting poll", job_id);
                                        if self.config.remote_worker {
                                            remote_fatal_err = Some(remote_worker::worker_unreachable(
                                                "polling status transkripsi",
                                                "job tidak ditemukan (404 — sesi Colab kemungkinan restart)",
                                            ));
                                        }
                                        break;
                                    }
                                    if self.config.remote_worker
                                        && (status_code == reqwest::StatusCode::UNAUTHORIZED
                                            || status_code == reqwest::StatusCode::FORBIDDEN)
                                    {
                                        remote_fatal_err = Some(format!(
                                            "Worker Colab menolak autentikasi polling transkripsi (HTTP {status_code}). Periksa CLIPFORGE_SIDECAR_TOKEN di .env.mode2."
                                        ));
                                        break;
                                    }
                                    if self.config.remote_worker && status_code.is_server_error() {
                                        consecutive_poll_errors += 1;
                                        warn!(
                                            "Whisper remote poll HTTP {} for job {} ({}x)",
                                            status_code, job_id, consecutive_poll_errors
                                        );
                                        if consecutive_poll_errors >= 10 {
                                            remote_fatal_err = Some(remote_worker::worker_unreachable(
                                                "polling status transkripsi",
                                                &format!("HTTP {status_code}"),
                                            ));
                                            break;
                                        }
                                        continue;
                                    }
                                    consecutive_poll_errors = 0;
                                    if let Ok(data) = chk.json::<serde_json::Value>().await {
                                        let pct = data.get("pct").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                                        let dev_str = data.get("device").and_then(|v| v.as_str()).unwrap_or("cuda").to_uppercase();
                                        let overall_p = 0.55 + (pct / 100.0) * 0.15;
                                        let label = format!("Mentranskripsi audio ({}) {:.0}%", dev_str, pct);
                                        let bucket = (pct / 10.0).floor() as i32;
                                        if pct > 0.0 && bucket > last_logged_bucket {
                                            last_logged_bucket = bucket;
                                            self.log_step(
                                                main_job_id,
                                                "transcribe",
                                                overall_p,
                                                &label,
                                                &format!("Faster-Whisper {} sedang memproses audio ({:.0}%)...", dev_str, pct),
                                            ).await;
                                        } else {
                                            self.set_progress(main_job_id, "transcribe", overall_p, &label).await;
                                        }

                                        let status = data.get("status").and_then(|v| v.as_str()).unwrap_or("");
                                        if status == "done" || status == "failed" {
                                            sidecar_guard.disarm();
                                        }

                                        if status == "done" {
                                            let dev_str = data.get("result").and_then(|r| r.get("device")).and_then(|v| v.as_str()).unwrap_or("cuda").to_uppercase();
                                            info!("Transcription job {} finished on device: {} in {:.2}s", job_id, dev_str, transcribe_started_at.elapsed().as_secs_f64());

                                            let mut rows_to_save: Vec<(i32, f64, f64, String)> = Vec::new();
                                            if let Some(segments) = data
                                                .get("result")
                                                .and_then(|r| r.get("segments"))
                                                .and_then(|s| s.as_array())
                                            {
                                                for seg in segments {
                                                    if let Some(words) = seg.get("words").and_then(|w| w.as_array()) {
                                                        for w in words {
                                                            let word_text = w.get("word").and_then(|v| v.as_str()).unwrap_or("").trim();
                                                            let w_start = w.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                                            let w_end = w.get("end").and_then(|v| v.as_f64()).unwrap_or(w_start + 0.25);
                                                            if !word_text.is_empty() {
                                                                let idx = rows_to_save.len() as i32;
                                                                rows_to_save.push((idx, w_start, w_end, word_text.to_string()));
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            let w_idx = rows_to_save.len() as i32;
                                            if !rows_to_save.is_empty() {
                                                let mut tx = self
                                                    .pool
                                                    .begin()
                                                    .await
                                                    .map_err(|e| CoreError::ExternalService(format!("Failed to start transcript tx: {}", e)))?;
                                                for chunk in rows_to_save.chunks(1000) {
                                                    let idxs: Vec<i32> = chunk.iter().map(|r| r.0).collect();
                                                    let starts: Vec<f64> = chunk.iter().map(|r| r.1).collect();
                                                    let ends: Vec<f64> = chunk.iter().map(|r| r.2).collect();
                                                    let words: Vec<String> = chunk.iter().map(|r| r.3.clone()).collect();
                                                    sqlx::query(
                                                        r#"
                                                        INSERT INTO transcript_words (source_id, idx, start_s, end_s, word)
                                                        SELECT $1, idx, start_s::numeric, end_s::numeric, word
                                                        FROM UNNEST($2::int4[], $3::float8[], $4::float8[], $5::text[])
                                                            AS t(idx, start_s, end_s, word)
                                                        ON CONFLICT (source_id, idx) DO UPDATE
                                                        SET start_s = EXCLUDED.start_s, end_s = EXCLUDED.end_s, word = EXCLUDED.word
                                                        "#
                                                    )
                                                    .bind(source_id)
                                                    .bind(&idxs)
                                                    .bind(&starts)
                                                    .bind(&ends)
                                                    .bind(&words)
                                                    .execute(&mut *tx)
                                                    .await
                                                    .map_err(|e| CoreError::ExternalService(format!("Failed to batch-save words: {}", e)))?;
                                                }
                                                tx.commit()
                                                    .await
                                                    .map_err(|e| CoreError::ExternalService(format!("Failed to commit transcript tx: {}", e)))?;
                                            }

                                            info!("Saved {} transcript words to database in {:.2}s", w_idx, transcribe_started_at.elapsed().as_secs_f64());
                                            if w_idx > 0 {
                                                transcription_succeeded = true;
                                            } else {
                                                warn!("Whisper transcription returned 0 words (empty transcript) on device {}", dev_str);
                                            }
                                            break;
                                        } else if status == "failed" {
                                            let err_msg = data.get("error").and_then(|v| v.as_str()).unwrap_or("Sidecar job failed");
                                            warn!("Whisper transcription failed: {}", err_msg);
                                            if self.config.remote_worker {
                                                remote_fatal_err = Some(format!("Transkripsi worker Colab gagal: {err_msg}"));
                                            }
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        error!("Whisper sidecar response missing job_id: {}", body);
                        if self.config.remote_worker {
                            remote_fatal_err = Some(format!(
                                "Respons transkripsi worker Colab tidak berisi job_id: {body}"
                            ));
                        }
                    }
            }
        }

        if let Some(err) = remote_fatal_err {
            return Err(CoreError::ExternalService(err));
        }

        if !transcription_succeeded {
            warn!("Transkripsi audio tidak menghasilkan segmen baru, memeriksa kata yang sudah ada di database...");
        }



        let batch_id = self
            .create_generation_batch(
                source_id,
                main_job_id,
                "initial",
                brief.clip_count as i32,
                0,
                brief.clip_count as i32,
            )
            .await
            .ok();

        self.run_scoring_and_insert(
            source_id,
            Some(audio_proxy),
            duration_s,
            &brief,
            main_job_id,
            batch_id,
            "initial",
            0.70,
        )
        .await?;

        Ok(())
    }

    async fn create_generation_batch(
        &self,
        source_id: Uuid,
        job_id: Option<Uuid>,
        mode: &str,
        target_count: i32,
        existing_count: i32,
        requested_delta: i32,
    ) -> Result<Uuid, CoreError> {
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO clip_generation_batches (
                source_id, job_id, mode, target_count, existing_count, requested_delta, status
            )
            VALUES ($1, $2, $3, $4, $5, $6, 'running')
            RETURNING id
            "#,
        )
        .bind(source_id)
        .bind(job_id)
        .bind(mode)
        .bind(target_count)
        .bind(existing_count)
        .bind(requested_delta)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to create generation batch: {}", e)))?;
        Ok(id)
    }

    async fn finish_generation_batch(
        &self,
        batch_id: Option<Uuid>,
        generated_count: i32,
        status: &str,
        reason: Option<&str>,
    ) {
        let Some(id) = batch_id else { return };
        let _ = sqlx::query(
            r#"
            UPDATE clip_generation_batches
            SET generated_count = $2,
                status = $3,
                reason = $4,
                completed_at = now()
            WHERE id = $1
            "#,
        )
        .bind(id)
        .bind(generated_count)
        .bind(status)
        .bind(reason)
        .execute(&self.pool)
        .await;
    }

    /// Generate klip tambahan secara inkremental tanpa menghapus/mengubah klip yang sudah ada.
    pub async fn process_incremental_analyze(
        &self,
        source_id: Uuid,
        target_count: usize,
        mode: &str,
        batch_id: Option<Uuid>,
        main_job_id: Option<Uuid>,
    ) -> Result<(), CoreError> {
        info!(
            "Starting incremental {} clip generation for source {} (target={})",
            mode, source_id, target_count
        );

        let source_row = sqlx::query(
            "SELECT duration_s::float8 as duration_s, proxy_audio_path, proxy_video_path, path, options FROM sources WHERE id = $1",
        )
        .bind(source_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to fetch source: {}", e)))?;

        let mut duration_s: f64 = source_row.get::<Option<f64>, _>("duration_s").unwrap_or(0.0);
        let proxy_audio_opt: Option<String> = source_row.get("proxy_audio_path");
        let proxy_video_opt: Option<String> = source_row.get("proxy_video_path");
        let source_path_str: String = source_row.get("path");
        let raw_options: serde_json::Value = source_row.get("options");

        let mut brief = Brief::from_options(&raw_options)?;
        brief.clip_count = target_count.clamp(1, 50) as u8;

        let media_source_path = [
            proxy_video_opt.as_deref(),
            (!source_path_str.is_empty()).then_some(source_path_str.as_str()),
        ]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .find(|p| p.is_file());

        if duration_s <= 0.0 {
            if let Some(ref media_path) = media_source_path {
                if let Ok(probed) = FfmpegMedia::probe_duration(media_path).await {
                    if probed > 0.0 {
                        duration_s = probed;
                        let _ = sqlx::query("UPDATE sources SET duration_s = $1::numeric WHERE id = $2")
                            .bind(duration_s)
                            .bind(source_id)
                            .execute(&self.pool)
                            .await;
                    }
                }
            }
        }
        if duration_s <= 0.0 {
            let msg = "Durasi video tidak valid atau 0 detik";
            self.finish_generation_batch(batch_id, 0, "failed", Some(msg)).await;
            return Err(CoreError::Validation(msg.into()));
        }

        // Gunakan audio proxy yang sudah ada; jika hilang, ekstrak cepat dari video lokal/proxy bila tersedia.
        let proxies_dir = self.config.work_dir.join("proxies");
        let fallback_audio = proxies_dir.join(format!("{}_audio.wav", source_id));
        let mut resolved_audio: Option<PathBuf> = proxy_audio_opt
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| fallback_audio.is_file().then_some(fallback_audio.clone()));

        if resolved_audio.is_none() {
            if let Some(ref media_path) = media_source_path {
                self.log_step(
                    main_job_id,
                    "analyze",
                    0.05,
                    "Menyiapkan Audio Analisis",
                    "Audio proxy belum ada, mengekstrak audio 16 kHz cepat...",
                )
                .await;
                let _ = tokio::fs::create_dir_all(&proxies_dir).await;
                if self.build_audio_proxy(media_path, &fallback_audio, main_job_id).await.is_ok() {
                    let _ = sqlx::query("UPDATE sources SET proxy_audio_path = $1 WHERE id = $2")
                        .bind(fallback_audio.to_string_lossy().to_string())
                        .bind(source_id)
                        .execute(&self.pool)
                        .await;
                    resolved_audio = Some(fallback_audio);
                }
            }
        }

        let word_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM transcript_words WHERE source_id = $1",
        )
        .bind(source_id)
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);

        // Jika proyek lama sama sekali belum memiliki transkrip maupun klip, jalankan jalur transkripsi penuh.
        let existing_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM clips WHERE source_id = $1",
        )
        .bind(source_id)
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);

        if word_count == 0 && existing_count == 0 {
            if let Some(ref audio) = resolved_audio {
                return self.process_transcribe_and_analyze(source_id, audio, main_job_id).await;
            }
        }

        let effective_batch = match batch_id {
            Some(id) => Some(id),
            None => self
                .create_generation_batch(
                    source_id,
                    main_job_id,
                    mode,
                    brief.clip_count as i32,
                    existing_count as i32,
                    (brief.clip_count as i32 - existing_count as i32).max(0),
                )
                .await
                .ok(),
        };

        let res = self
            .run_scoring_and_insert(
                source_id,
                resolved_audio.as_deref(),
                duration_s,
                &brief,
                main_job_id,
                effective_batch,
                mode,
                0.12,
            )
            .await;

        if let Err(ref e) = res {
            self.finish_generation_batch(effective_batch, 0, "failed", Some(&e.to_string())).await;
        }
        res.map(|_| ())
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_scoring_and_insert(
        &self,
        source_id: Uuid,
        audio_proxy: Option<&Path>,
        duration_s: f64,
        brief: &Brief,
        main_job_id: Option<Uuid>,
        batch_id: Option<Uuid>,
        mode: &str,
        progress_base: f32,
    ) -> Result<usize, CoreError> {
        let map_p = |frac: f32| -> f32 {
            (progress_base + frac.clamp(0.0, 1.0) * (0.98 - progress_base)).clamp(0.01, 0.99)
        };

        // Ambil semua kata transkrip dari database
        let word_rows = sqlx::query(
            r#"
            SELECT idx, start_s::float8 as start_s, end_s::float8 as end_s, word
            FROM transcript_words
            WHERE source_id = $1
            ORDER BY idx ASC
            "#,
        )
        .bind(source_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to query transcript words: {}", e)))?;

        let all_words: Vec<TranscriptWord> = word_rows
            .into_iter()
            .map(|r| TranscriptWord {
                idx: r.get("idx"),
                start_s: r.get("start_s"),
                end_s: r.get("end_s"),
                word: r.get("word"),
                interpolated: false,
            })
            .collect();

        // Ambil klip yang sudah ada agar klip lama & edit user tetap aman dan tidak terduplikasi
        if mode == "regenerate" {
            let _ = sqlx::query("DELETE FROM clips WHERE source_id = $1")
                .bind(source_id)
                .execute(&self.pool)
                .await;
        }

        let existing_rows = sqlx::query(
            r#"
            SELECT start_s::float8 as start_s, end_s::float8 as end_s, fingerprint
            FROM clips
            WHERE source_id = $1
            ORDER BY start_s ASC
            "#,
        )
        .bind(source_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to query existing clips: {}", e)))?;

        let existing_refs: Vec<ExistingClipRef> = existing_rows
            .into_iter()
            .map(|r| {
                let s: f64 = r.get("start_s");
                let e: f64 = r.get("end_s");
                let fp: Option<String> = r.try_get("fingerprint").ok().flatten();
                ExistingClipRef {
                    start_s: s,
                    end_s: e,
                    text: window_text(&all_words, s, e),
                    fingerprint: fp,
                }
            })
            .collect();

        let existing_count = existing_refs.len();
        let target_total = brief.clip_count as usize;
        let needed_count = if mode == "append" || !existing_refs.is_empty() {
            target_total.saturating_sub(existing_count)
        } else {
            target_total
        };

        if needed_count == 0 {
            let msg = format!(
                "Proyek sudah memiliki {} klip (target: {}). Klip sebelumnya tetap dipertahankan.",
                existing_count, target_total
            );
            self.finish_generation_batch(batch_id, 0, "done", Some(&msg)).await;
            let _ = sqlx::query("UPDATE sources SET status = 'ready' WHERE id = $1")
                .bind(source_id)
                .execute(&self.pool)
                .await;
            self.log_step(main_job_id, "done", 1.0, "Target Klip Terpenuhi", &msg).await;
            return Ok(0);
        }

        // PRD OPT-13 & Bagian 5: Hitung speech_ratio untuk mendeteksi mode audio-visual
        let total_speech_s: f64 = all_words.iter().map(|w| (w.end_s - w.start_s).max(0.0)).sum();
        let speech_ratio = if duration_s > 0.0 { (total_speech_s / duration_s) as f32 } else { 0.0 };
        let is_audiovisual_mode = speech_ratio < 0.25;

        if is_audiovisual_mode && brief.niche.is_speech_centric() {
            warn!(
                "speech_ratio rendah ({:.1}%). Niche ucapan dialihkan ke mode audio-visual adaptif.",
                speech_ratio * 100.0
            );
        }

        self.log_step(
            main_job_id,
            "analyze",
            map_p(0.05),
            if existing_count > 0 {
                "Memindai Kandidat Tambahan"
            } else {
                "Transkripsi Siap"
            },
            &format!(
                "Memuat {} kata transkrip (sudah ada {} klip, target {} klip -> cari +{}). Mengekstrak profil audio RMS...",
                all_words.len(),
                existing_count,
                target_total,
                needed_count
            ),
        )
        .await;

        // Ekstraksi profil energi audio RMS (PRD OPT-02)
        let rms_profile = match audio_proxy.filter(|p| p.is_file()) {
            Some(audio) => FfmpegMedia::extract_audio_rms_profile(audio, 1.0)
                .await
                .unwrap_or_default(),
            None => Vec::new(),
        };

        self.log_step(
            main_job_id,
            "analyze",
            map_p(0.20),
            "Pemindaian Momen Seluruh Video",
            &format!(
                "Membangun kandidat momen di seluruh durasi video ({:.0} detik) sambil menyaring {} klip yang sudah ada...",
                duration_s,
                existing_count
            ),
        )
        .await;

        // Bangun window kandidat sesuai niche (kalimat / peristiwa / sliding)
        let (min_duration, max_duration) = brief.duration_preset.min_max_duration();
        let niche_profile = NicheProfile::for_niche(brief.niche);
        let mut weights = niche_profile.weights.clone();
        if is_audiovisual_mode {
            // Turunkan bobot text_hook bila video minim ucapan
            weights.text_hook = 0.05;
        }
        let is_best_highlights = brief.video_goal == Goal::BestHighlights;
        let llm = OllamaLlm::new(&self.config.ollama_url, &self.config.ollama_model);
        let requested_v2 = brief.selection_engine.eq_ignore_ascii_case("v2");
        let v2_eligible = brief.niche == clipforge_core::Niche::Gaming;
        if requested_v2 && !v2_eligible {
            warn!("V2 dipilih tapi tidak berlaku (khusus Gaming), memakai V1");
        }
        let use_v2_gaming =
            (requested_v2 || clipforge_core::feature_flags().ai_director_v2) && v2_eligible;
        let mut v2_provenance: Vec<((f64, f64), serde_json::Value)> = Vec::new();
        let v2_selected_clips = if use_v2_gaming {
            self.try_run_v2_gaming_selection(
                main_job_id,
                &llm,
                &brief,
                &all_words,
                &rms_profile,
                duration_s,
                min_duration,
                max_duration,
                needed_count,
                &mut v2_provenance,
            )
            .await
        } else {
            None
        };

        let actual_engine = if v2_selected_clips.is_some() {
            "v2"
        } else {
            "v1"
        };
        let selected_clips = if let Some(v2_clips) = v2_selected_clips {
            v2_clips
        } else {
        let slot_budget_s = duration_s / (target_total.max(1) as f64);
        let window_max_duration = if slot_budget_s < (min_duration + max_duration) * 0.55 {
            (slot_budget_s * 1.15).clamp(min_duration, max_duration)
        } else {
            max_duration
        };
        let facts = MediaFacts {
            duration_s,
            words: &all_words,
            rms_profile: &rms_profile,
            min_duration,
            max_duration: window_max_duration,
            audiovisual: is_audiovisual_mode,
        };
        let ranges = build_windows(&niche_profile, &facts);
        info!(
            "Niche {:?} strategy={:?} → {} jendela kandidat",
            brief.niche,
            niche_profile.strategy,
            ranges.len()
        );
        let max_rms = rms_profile.iter().copied().fold(0.0001f32, f32::max);
        let mut candidate_windows = Vec::new();
        for (w_start, w_end) in ranges {
            let dur = w_end - w_start;
            if dur < min_duration {
                continue;
            }
            let words_in_window: Vec<&TranscriptWord> = all_words
                .iter()
                .filter(|w| w.end_s > w_start && w.start_s < w_end)
                .collect();
            let speech_density = (words_in_window.len() as f32 / dur as f32 / 3.5).clamp(0.0, 1.0);
            // Abaikan window kosong kata bila dalam niche ucapan
            if brief.niche.is_speech_centric()
                && !is_audiovisual_mode
                && words_in_window.len() < 5
                && !all_words.is_empty()
            {
                continue;
            }
            let audio_energy = if !rms_profile.is_empty() {
                let idx_start = (w_start as usize).min(rms_profile.len().saturating_sub(1));
                let idx_end = (w_end as usize).min(rms_profile.len());
                let slice = &rms_profile[idx_start..idx_end.max(idx_start + 1)];
                let avg_rms = slice.iter().sum::<f32>() / slice.len() as f32;
                (avg_rms / max_rms).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let energy_spike = if !rms_profile.is_empty() {
                let local_start = ((w_start - 30.0).max(0.0) as usize).min(rms_profile.len());
                let local_end = ((w_end + 30.0) as usize).min(rms_profile.len());
                let local_slice = &rms_profile[local_start..local_end.max(local_start + 1)];
                let local_avg = local_slice.iter().sum::<f32>() / local_slice.len() as f32;
                ((audio_energy - (local_avg / max_rms)).max(0.0) * 2.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut text = window_text(&all_words, w_start, w_end);
            // Gaming/event peaks sering tanpa VO tepat di tengah — ambil ucapan terdekat.
            if text.trim().is_empty()
                && (is_audiovisual_mode || brief.niche.is_event_centric())
            {
                text = nearest_window_text(&all_words, w_start, w_end, 12.0);
            }
            // Proxy text_hook sebelum LLM: jaga obrolan penting masuk shortlist
            let talk_interest = estimate_conversation_interest(&text);
            let signals = ClipSignals {
                audio_energy: Some(audio_energy),
                scene_motion: None,
                audio_event: None,
                visual_epic: None,
                text_hook: Some(talk_interest),
                speech_density: Some(speech_density),
                energy_spike: Some(energy_spike),
            };
            candidate_windows.push(CandidateWindow {
                start_s: w_start,
                end_s: w_end,
                signals,
                score: 0.0,
                reason: format!("niche:{}", brief.niche.as_str()),
                text,
            });
        }

        // PRD Bagian 6 Langkah 3: Konversi semua sinyal mentah ke peringkat persentil (0 s.d. 1) per video
        if !candidate_windows.is_empty() {
            let raw_speech: Vec<f32> = candidate_windows.iter().map(|c| c.signals.speech_density.unwrap_or(0.0)).collect();
            let raw_audio: Vec<f32> = candidate_windows.iter().map(|c| c.signals.audio_energy.unwrap_or(0.0)).collect();
            let raw_spike: Vec<f32> = candidate_windows.iter().map(|c| c.signals.energy_spike.unwrap_or(0.0)).collect();
            let raw_talk: Vec<f32> = candidate_windows.iter().map(|c| c.signals.text_hook.unwrap_or(0.0)).collect();

            let pr_speech = compute_percentile_ranks(&raw_speech);
            let pr_audio = compute_percentile_ranks(&raw_audio);
            let pr_spike = compute_percentile_ranks(&raw_spike);
            let pr_talk = compute_percentile_ranks(&raw_talk);

            for (i, cand) in candidate_windows.iter_mut().enumerate() {
                cand.signals.speech_density = Some(pr_speech[i]);
                cand.signals.audio_energy = Some(pr_audio[i]);
                cand.signals.energy_spike = Some(pr_spike[i]);
                cand.signals.text_hook = Some(pr_talk[i]);
                cand.score = compute_composite_score_advanced(
                    &cand.signals,
                    &weights.pre_llm_weights(),
                    is_best_highlights,
                );
            }
            // Naikkan kandidat berlonjakan energi agar masuk shortlist LLM
            apply_climax_boost(&mut candidate_windows);
        }

        info!("Total candidate windows generated across video: {}", candidate_windows.len());

        // Saring kandidat yang duplikat/tumpang tindih dengan klip lama sebelum shortlist LLM
        let fresh_candidates = filter_non_duplicate_candidates(candidate_windows, &existing_refs, 0.35, 0.40);
        info!(
            "Fresh non-duplicate candidates after filtering {} existing clips: {}",
            existing_count,
            fresh_candidates.len()
        );

        if fresh_candidates.is_empty() {
            let msg = format!(
                "Tidak ada kandidat klip baru yang tidak tumpang tindih dengan {} klip yang sudah ada (durasi video {:.0}s).",
                existing_count, duration_s
            );
            let status = if existing_count > 0 { "partial" } else { "done" };
            self.finish_generation_batch(batch_id, 0, status, Some(&msg)).await;
            let _ = sqlx::query("UPDATE sources SET status = 'ready' WHERE id = $1")
                .bind(source_id)
                .execute(&self.pool)
                .await;
            self.log_step(main_job_id, "done", 1.0, "Kandidat Habis", &msg).await;
            return Ok(0);
        }

        // Shortlist lebar + beragam dari kandidat yang belum terpakai
        let k1 = (needed_count * 4).clamp(20, 160);
        let shortlist = select_diverse_shortlist(fresh_candidates, k1, 0.45);

        self.log_step(
            main_job_id,
            "analyze",
            map_p(0.40),
            "Evaluasi AI Hook (Ollama LLM)",
            &format!(
                "Ollama {} sedang menganalisis {} kandidat baru untuk target +{} klip...",
                self.config.ollama_model,
                shortlist.len(),
                needed_count
            ),
        )
        .await;

        let goal_multiplier = match brief.video_goal {
            Goal::Viral => 1.25,
            Goal::BestHighlights => 1.15,
            Goal::Entertainment => 1.10,
            Goal::Education => 1.05,
        };

        let brief_context = format!(
            "Niche: {}. Video Goal: {}. Target Audience: {}. Custom Prompt: {}",
            brief.niche.as_str(),
            brief.video_goal.as_str(),
            brief.target_audience,
            brief.custom_prompt
        );

        let mut evaluated_windows = Vec::new();
        let shortlist_len = shortlist.len().max(1);
        for (i, mut cand) in shortlist.into_iter().enumerate() {
            if i % 4 == 0 {
                let frac = 0.40 + 0.35 * (i as f32 / shortlist_len as f32);
                self.set_progress(
                    main_job_id,
                    "analyze",
                    map_p(frac),
                    &format!("Evaluasi kandidat baru {}/{}...", i + 1, shortlist_len),
                )
                .await;
            }
            if !cand.text.trim().is_empty() {
                match llm
                    .evaluate_window_text(&cand.text, &brief_context, brief.language.as_str())
                    .await
                {
                    Ok(eval) => {
                        let tx_score = eval.composite_text_hook_with_goal(goal_multiplier);
                        cand.signals.text_hook = Some(tx_score);
                        cand.reason = eval.reason;
                    }
                    Err(e) => {
                        warn!("LLM evaluation failed for window [{:.1}-{:.1}]: {}", cand.start_s, cand.end_s, e);
                        cand.signals.text_hook = None;
                        cand.reason = "Momen terdeteksi dari lonjakan energi audio dan kepadatan bicara".to_string();
                    }
                }
            } else {
                cand.signals.text_hook = None;
                let energy = cand.signals.audio_energy.unwrap_or(0.0);
                let spike = cand.signals.energy_spike.unwrap_or(0.0);
                cand.reason = format!(
                    "Puncak aksi {:.0}–{:.0}s (energi {:.0}%, lonjakan {:.0}%)",
                    cand.start_s,
                    cand.end_s,
                    energy * 100.0,
                    spike * 100.0
                );
            }

            cand.score = compute_composite_score_advanced(&cand.signals, &weights, is_best_highlights);
            evaluated_windows.push(cand);
        }

        // Klimaks audio dinaikkan sebelum seleksi akhir
        apply_climax_boost(&mut evaluated_windows);

        let (min_dur, max_dur) = brief.duration_preset.min_max_duration();
        let avg_clip = ((min_dur + max_dur) / 2.0).clamp(15.0, 90.0);
        let min_gap = adaptive_min_gap_s(duration_s, target_total, avg_clip);
        info!(
            "Seleksi akhir: target_total={} existing={} needed={} gap_adaptif={:.1}s (durasi video {:.0}s, rata klip {:.0}s)",
            target_total, existing_count, needed_count, min_gap, duration_s, avg_clip
        );

        let selected_clips = select_incremental_clips(
            evaluated_windows,
            &existing_refs,
            needed_count,
            min_gap,
            0.32,
        );
        selected_clips
        };

        self.log_step(
            main_job_id,
            "analyze",
            map_p(0.80),
            "Menghasilkan Metadata Klip",
            &format!(
                "Membuat judul cerdas untuk {} klip tambahan (total menjadi {}/{})...",
                selected_clips.len(),
                existing_count + selected_clips.len(),
                target_total
            ),
        )
        .await;

        let mut inserted_count = 0usize;
        let total_after = existing_count + selected_clips.len();
        let niche_label = brief.niche.as_str();
        let mut v2_accepted_finished: Vec<(f64, f64)> = Vec::new();

        for (idx, clip) in selected_clips.iter().enumerate() {
            let ordinal = existing_count + idx + 1;
            // Terapkan finishing margin (0.3s sebelum, 0.4s setelah) + V2 post-finishing guard
            let (raw_fin_start, raw_fin_end) = apply_finishing_margins(clip.start_s, clip.end_s, duration_s);
            let matched_prov = v2_provenance
                .iter()
                .find(|((s, e), _)| (*s - clip.start_s).abs() < 1e-3 && (*e - clip.end_s).abs() < 1e-3)
                .map(|(_, p)| p);
            let (finished_start, finished_end) = if let Some(prov) = matched_prov {
                let cs = prov.get("core_start_s").and_then(|v| v.as_f64()).unwrap_or(clip.start_s);
                let ce = prov.get("core_end_s").and_then(|v| v.as_f64()).unwrap_or(clip.end_s);
                match clipforge_scoring::event_selector::enforce_post_finishing_overlap_guard(
                    raw_fin_start,
                    raw_fin_end,
                    clip.start_s,
                    clip.end_s,
                    cs,
                    ce,
                    min_duration,
                    max_duration,
                    &v2_accepted_finished,
                    0.30,
                ) {
                    Some(bounds) => {
                        v2_accepted_finished.push(bounds);
                        bounds
                    }
                    None => {
                        warn!(
                            "Post-finishing V2 overlap/invariant guard skipped clip [{:.2}, {:.2}]",
                            raw_fin_start, raw_fin_end
                        );
                        continue;
                    }
                }
            } else {
                (raw_fin_start, raw_fin_end)
            };

            let clip_text = if !clip.text.trim().is_empty() {
                clip.text.clone()
            } else {
                all_words
                    .iter()
                    .filter(|w| w.end_s > finished_start && w.start_s < finished_end)
                    .map(|w| w.word.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            };

            let nearby = if clip_text.trim().is_empty() {
                nearest_window_text(&all_words, finished_start, finished_end, 15.0)
            } else {
                String::new()
            };
            let meta_text = if !clip_text.trim().is_empty() {
                clip_text.clone()
            } else {
                nearby.clone()
            };

            let energy = clip.signals.audio_energy.unwrap_or(0.5);
            let spike = clip.signals.energy_spike.unwrap_or(0.0);

            let meta = if !meta_text.trim().is_empty()
                && !is_audiovisual_mode
                && !brief.niche.is_event_centric()
            {
                llm.generate_metadata(&meta_text, brief.language.as_str(), "youtube", 75)
                    .await
                    .unwrap_or_else(|_| {
                        let sample_title = meta_text
                            .split_whitespace()
                            .take(6)
                            .collect::<Vec<_>>()
                            .join(" ");
                        let clean_title = if sample_title.is_empty() {
                            format!("Klip Momen #{}", ordinal)
                        } else {
                            sample_title
                        };
                        clipforge_llm::ClipMetadata {
                            title: clean_title,
                            description: format!(
                                "Sorotan pilihan ClipForge AI:\n\"{}\"",
                                meta_text
                            ),
                            hashtags: vec!["#Shorts".to_string(), "#ClipForge".to_string()],
                            hook_headline: Some(format!("MOMEN #{}", ordinal)),
                        }
                    })
            } else if is_audiovisual_mode
                || brief.niche.is_event_centric()
                || meta_text.trim().is_empty()
            {
                llm.generate_metadata_action_clip(
                    brief.language.as_str(),
                    "youtube",
                    75,
                    ordinal,
                    total_after,
                    finished_start,
                    finished_end,
                    niche_label,
                    energy,
                    spike,
                    &meta_text,
                    &clip.reason,
                )
                .await
                .unwrap_or_else(|e| {
                    warn!("Action metadata LLM gagal klip {}: {e}", ordinal);
                    fallback_action_metadata(
                        ordinal,
                        finished_start,
                        finished_end,
                        energy,
                        spike,
                    )
                })
            } else {
                llm.generate_metadata(&meta_text, brief.language.as_str(), "youtube", 75)
                    .await
                    .unwrap_or_else(|_| {
                        fallback_action_metadata(
                            ordinal,
                            finished_start,
                            finished_end,
                            energy,
                            spike,
                        )
                    })
            };

            let mut features = ClipFeatures::default();
            features.signals = clip.signals.clone();
            if let Some(hh) = &meta.hook_headline {
                features.extra.insert("hook_headline".to_string(), serde_json::json!(hh));
            }
            features.extra.insert(
                "selection_engine".to_string(),
                serde_json::json!(actual_engine),
            );
            if let Some((_, prov)) = v2_provenance
                .iter()
                .find(|((s, e), _)| (*s - clip.start_s).abs() < 1e-3 && (*e - clip.end_s).abs() < 1e-3)
            {
                if let Some(tier) = prov.get("tier") {
                    features.extra.insert("tier".to_string(), tier.clone());
                }
                if let Some(sng) = prov.get("suspected_non_gameplay") {
                    features.extra.insert("suspected_non_gameplay".to_string(), sng.clone());
                }
                features.extra.insert("ai_director_provenance".to_string(), prov.clone());
            }
            let features_val = serde_json::to_value(&features).unwrap_or_default();

            let edit_spec = serde_json::json!({
                "crop_mode": brief.crop_mode.as_str(),
                "aspect_ratio": brief.aspect_ratio.as_str(),
                "hook_headline": meta.hook_headline,
                "captions": {
                    "preset": brief.caption_preset.as_str(),
                    "active_word_color": "#FFE600",
                    "words_per_page": 3,
                    "position_y": 0.72,
                    "uppercase": true,
                    "animation": "pop",
                    "overrides": []
                }
            });

            let fp = clip_fingerprint(finished_start, finished_end, &clip_text);

            sqlx::query(
                r#"
                INSERT INTO clips (
                    source_id, start_s, end_s, score, features, reason, title, description, hashtags,
                    state, edit_spec, generation_batch_id, fingerprint, created_at
                )
                VALUES ($1, $2::numeric, $3::numeric, $4, $5, $6, $7, $8, $9, 'candidate', $10, $11, $12, now())
                "#,
            )
            .bind(source_id)
            .bind(finished_start)
            .bind(finished_end)
            .bind(clip.score)
            .bind(features_val)
            .bind(&clip.reason)
            .bind(&meta.title)
            .bind(&meta.description)
            .bind(&meta.hashtags)
            .bind(edit_spec)
            .bind(batch_id)
            .bind(fp)
            .execute(&self.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to insert clip: {}", e)))?;

            inserted_count += 1;
        }

        let _ = llm.unload_model().await;

        sqlx::query("UPDATE sources SET status = 'ready' WHERE id = $1")
            .bind(source_id)
            .execute(&self.pool)
            .await
            .map_err(|e| CoreError::ExternalService(format!("Failed to update source status: {}", e)))?;

        let (batch_status, batch_reason, done_msg) = if inserted_count < needed_count {
            let reason = format!(
                "Berhasil menambah +{} dari +{} klip yang diminta (total sekarang {}/{}). Sisa durasi video ({:.0}s) atau kandidat non-duplikat tidak mencukupi.",
                inserted_count, needed_count, total_after, target_total, duration_s
            );
            ("partial", Some(reason.clone()), reason)
        } else if existing_count > 0 {
            let msg = format!(
                "Berhasil menambahkan +{} klip baru! Total sekarang {} klip (target {}).",
                inserted_count, total_after, target_total
            );
            ("done", None, msg)
        } else {
            let msg = format!(
                "Berhasil memilih {} momen epik dari seluruh durasi video!",
                inserted_count
            );
            ("done", None, msg)
        };

        self.finish_generation_batch(
            batch_id,
            inserted_count as i32,
            batch_status,
            batch_reason.as_deref(),
        )
        .await;

        self.log_step(main_job_id, "done", 1.0, "Pipeline Selesai", &done_msg)
            .await;

        info!("AI analysis completed for source {} (+{} clips)", source_id, inserted_count);

        Ok(inserted_count)
    }



    /// Mengambil halaman caption yang sudah dikelompokkan dan diterapkan override-nya (FR-62, FR-63, FR-65)

    pub async fn get_clip_captions(

        &self,

        clip_id: Uuid,

    ) -> Result<(Vec<CaptionPage>, CaptionPresetSpec, CaptionEditSpec), CoreError> {

        let clip_row = sqlx::query(

            r#"

            SELECT source_id, start_s::float8 as start_s, end_s::float8 as end_s, edit_spec, title, reason

            FROM clips

            WHERE id = $1

            "#,

        )

        .bind(clip_id)

        .fetch_optional(&self.pool)

        .await

        .map_err(|e| CoreError::ExternalService(format!("Failed to query clip: {}", e)))?;



        let Some(clip) = clip_row else {

            return Err(CoreError::NotFound(format!("Clip not found: {}", clip_id)));

        };



        let source_id: Uuid = clip.get("source_id");

        let start_s: f64 = clip.get("start_s");

        let end_s: f64 = clip.get("end_s");

        let edit_spec_val: serde_json::Value = clip.get("edit_spec");



        let edit_spec: CaptionEditSpec = edit_spec_val

            .get("captions")

            .and_then(|c| serde_json::from_value(c.clone()).ok())

            .unwrap_or_else(|| CaptionEditSpec {

                preset: Some("futuristic".to_string()),

                active_word_color: Some("#FFE600".to_string()),

                words_per_page: Some(3),

                position_y: Some(0.72),

                uppercase: Some(true),

                animation: Some("pop".to_string()),

                overrides: Vec::new(),

            });



        let preset_name = edit_spec.preset.as_deref().unwrap_or("futuristic");



        let preset: CaptionPresetSpec = match sqlx::query(

            "SELECT spec FROM style_presets WHERE kind = 'caption' AND name = $1",

        )

        .bind(preset_name)

        .fetch_optional(&self.pool)

        .await

        {

            Ok(Some(row)) => {

                let spec_val: serde_json::Value = row.get("spec");

                serde_json::from_value(spec_val).unwrap_or_else(|_| get_builtin_preset(preset_name))

            }

            _ => get_builtin_preset(preset_name),

        };



        // Filter kata yang bertumpang tindih dengan klip (PRD P6: end_s > $2 AND start_s < $3)

        let word_rows = sqlx::query(

            r#"

            SELECT idx, start_s::float8 as start_s, end_s::float8 as end_s, word

            FROM transcript_words

            WHERE source_id = $1 AND end_s > $2 AND start_s < $3

            ORDER BY idx ASC

            "#,

        )

        .bind(source_id)

        .bind(start_s)

        .bind(end_s)

        .fetch_all(&self.pool)

        .await

        .unwrap_or_default();



        let mut words: Vec<TranscriptWord> = word_rows

            .into_iter()

            .map(|r| TranscriptWord {

                idx: r.get("idx"),

                start_s: r.get("start_s"),

                end_s: r.get("end_s"),

                word: r.get("word"),

                interpolated: false,

            })

            .collect();

        // Gaming gamer_only: buang kata dialog in-game yang ditandai AI.
        if let Some(gl) = edit_spec_val.get("gaming_layout") {
            let mode = gl
                .get("transcript_mode")
                .and_then(|v| v.as_str())
                .unwrap_or("gamer_only");
            if mode == "gamer_only" {
                if let Some(drop) = gl.get("drop_word_idxs").and_then(|v| v.as_array()) {
                    let drop: std::collections::HashSet<i32> = drop
                        .iter()
                        .filter_map(|v| {
                            v.as_i64()
                                .or_else(|| v.as_u64().map(|u| u as i64))
                                .map(|i| i as i32)
                        })
                        .collect();
                    if !drop.is_empty() {
                        words.retain(|w| !drop.contains(&w.idx));
                    }
                }
            }
        }

        let pages = group_caption_pages(&words, start_s, end_s, &preset, Some(&edit_spec));



        Ok((pages, preset, edit_spec))

    }



    /// Menghasilkan isi file ASS untuk klip (FR-64)

    pub async fn get_clip_ass(&self, clip_id: Uuid) -> Result<String, CoreError> {

        let (pages, preset, edit_spec) = self.get_clip_captions(clip_id).await?;

        let ass_str = generate_ass(&pages, &preset, Some(&edit_spec), 1080, 1920, None);

        Ok(ass_str)

    }



    /// Append close footage setelah isi video (bukan overlay yang memotong detik terakhir).
    async fn append_close_footage_if_any(
        &self,
        clip_id: Uuid,
        video: &Path,
        edit_spec: &serde_json::Value,
        size: (u32, u32),
    ) {
        let media_dir = self.config.work_dir.join("media").join(clip_id.to_string());
        let Some((tail, dur_s)) = close_footage_tail(edit_spec, &media_dir) else {
            return;
        };
        if let Err(e) = FfmpegMedia::append_tail_video(video, &tail, dur_s, size, true).await {
            warn!("Close footage gagal di-append ke {:?}: {}", video, e);
        }
    }

    /// Prepend hook footage / cold-open di depan isi video.
    /// Prioritas: `hook_footage` (file eksternal) → `cold_open` (potongan dari sumber).
    ///
    /// Hook `timeline_only` / `enabled:false` = detik pembuka di render utama (angle/grid).
    /// Jangan prepend mentah — itu yang membuat bake letterbox tanpa grid + durasi lebih panjang.
    async fn prepend_hook_if_any(
        &self,
        clip_id: Uuid,
        video: &Path,
        edit_spec: &serde_json::Value,
        source_path: Option<&Path>,
        size: (u32, u32),
        clip_start_s: f64,
    ) {
        // Guard eksplisit: penanda timeline Hook bukan cold-open sungguhan.
        let co = edit_spec.get("cold_open");
        let co_timeline_only = co
            .and_then(|c| c.get("timeline_only"))
            .and_then(|v| v.as_bool())
            == Some(true);
        let co_enabled = co
            .and_then(|c| c.get("enabled"))
            .and_then(|v| v.as_bool())
            == Some(true);
        if co_timeline_only || (co.is_some() && !co_enabled) {
            // Masih boleh prepend file hook_footage eksternal bila enabled+file.
            let media_dir = self.config.work_dir.join("media").join(clip_id.to_string());
            if let Some((head, dur_s)) = hook_footage_head(edit_spec, &media_dir) {
                if let Err(e) =
                    FfmpegMedia::prepend_head_video(video, &head, dur_s, size, true).await
                {
                    warn!("Hook footage gagal di-prepend ke {:?}: {}", video, e);
                }
            }
            return;
        }
        let media_dir = self.config.work_dir.join("media").join(clip_id.to_string());
        if let Some((head, dur_s)) = hook_footage_head(edit_spec, &media_dir) {
            if let Err(e) = FfmpegMedia::prepend_head_video(video, &head, dur_s, size, true).await {
                warn!("Hook footage gagal di-prepend ke {:?}: {}", video, e);
            }
            return;
        }
        let Some((start_s, end_s)) = cold_open_range(edit_spec) else {
            return;
        };
        // Cold open enabled (bukan timeline_only) = Hook mandiri seperti Close:
        // prepend selalu, termasuk start ≈ IN bila user memilih rentang itu.
        let _ = clip_start_s;
        let Some(src) = source_path.filter(|p| p.is_file()) else {
            warn!("Cold open aktif tetapi path sumber tidak ada untuk klip {clip_id}");
            return;
        };
        let dur = (end_s - start_s).clamp(1.0, 4.0);
        let tmp = video.with_extension("coldopen.tmp.mp4");
        let cut = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-ss"])
            .arg(format!("{start_s:.3}"))
            .arg("-i")
            .arg(src.as_os_str())
            .args(["-t", &format!("{dur:.3}"), "-c", "copy", "-avoid_negative_ts", "make_zero"])
            .arg(tmp.as_os_str())
            .output()
            .await;
        let ok = matches!(cut, Ok(ref o) if o.status.success() && tmp.is_file());
        if !ok {
            let _ = tokio::fs::remove_file(&tmp).await;
            warn!("Cold open: gagal memotong sumber untuk klip {clip_id}");
            return;
        }
        if let Err(e) = FfmpegMedia::prepend_head_video(video, &tmp, dur, size, true).await {
            warn!("Cold open gagal di-prepend ke {:?}: {}", video, e);
        }
        let _ = tokio::fs::remove_file(&tmp).await;
    }

    /// Occlusion orang di atas layer belakang: judul `hook_behind`, caption `caption_behind`,
    /// dan/atau media mode `behind`. Mask dari sidecar `/v1/person-matte`.
    /// Caption behind (Poins / ala Social Pro): ASS caption di layer tengah —
    /// video bersih → teks → orang ber-mask (tepi rambut/bahu rapi).
    /// `video_start_abs_s` = detik absolut sumber di t=0 file `video`.
    /// `clip_start_s` = awal klip di sumber (konversi waktu clip-relatif → file).
    /// `behind_captions_ass` = dokumen ASS lockup (waktu relatif awal klip).
    async fn apply_behind_layers(
        &self,
        video: &Path,
        clean: Option<&Path>,
        motion_spec: &serde_json::Value,
        edit_spec: &serde_json::Value,
        video_start_abs_s: f64,
        clip_start_s: f64,
        duration_s: f64,
        size: (u32, u32),
        draft: bool,
        behind_captions_ass: Option<&Path>,
        progress: Option<&(dyn Fn(f64) + Send + Sync)>,
    ) -> Result<(), CoreError> {
        let hook_offset = (video_start_abs_s - clip_start_s).max(0.0);
        let title = clipforge_media::behind_text::behind_title(motion_spec).and_then(|mut t| {
            t.start_s = (t.start_s - hook_offset).max(0.0);
            t.end_s = (t.end_s - hook_offset).min(duration_s);
            (t.end_s - t.start_s >= 0.3).then_some(t)
        });
        let media_spans = behind_media_spans(edit_spec, video_start_abs_s, duration_s);
        let title_span = title.as_ref().map(|t| (t.start_s, t.end_s));
        let caption_doc = match behind_captions_ass {
            Some(p) if p.exists() => {
                let raw = tokio::fs::read_to_string(p).await.unwrap_or_default();
                let shifted = clipforge_media::behind_text::shift_ass_times(&raw, -hook_offset);
                (!shifted.trim().is_empty()).then_some(shifted)
            }
            _ => None,
        };
        let caption_behind = caption_doc.is_some();
        // Hanya matte di rentang Dialogue ASS (bukan 0..durasi penuh) — preview Poins ~81s
        // sebelumnya memicu puluhan request sidecar berurutan dan tampak "macet" di 98%.
        let caption_spans: Vec<(f64, f64)> = caption_doc
            .as_ref()
            .map(|doc| {
                let raw = clipforge_media::behind_text::ass_dialogue_spans(doc)
                    .into_iter()
                    .map(|(a, b)| (a.max(0.0), b.min(duration_s)))
                    .filter(|(a, b)| b - a >= 0.05)
                    .collect::<Vec<_>>();
                if raw.is_empty() && caption_behind && duration_s >= 0.3 {
                    vec![(0.0, duration_s.min(12.0))]
                } else {
                    merge_spans(raw, 0.75)
                }
            })
            .unwrap_or_default();
        let mut spans = media_spans.clone();
        spans.extend(title_span);
        spans.extend(caption_spans.iter().copied());
        let spans = merge_spans(spans, 0.5);
        if spans.is_empty() {
            return Ok(());
        }
        // Preview: chunk lebih besar → lebih sedikit round-trip sidecar.
        let spans: Vec<(f64, f64)> = if draft {
            const CHUNK: f64 = 8.0;
            let mut out = Vec::new();
            for (a, b) in spans {
                let mut t = a;
                while t < b - 0.05 {
                    let e = (t + CHUNK).min(b);
                    out.push((t, e));
                    t = e;
                }
            }
            out
        } else {
            spans
        };

        let clean = clean.filter(|c| c.exists());
        let seg_video = clean.unwrap_or(video);
        let pad = if draft { 0.04 } else { 0.08 };
        let matte_base_seed = base_preview_cache_key(
            clip_start_s,
            clip_start_s + duration_s,
            edit_spec,
            motion_spec,
        );
        let mattes_root = self.config.work_dir.join("previews").join("mattes");
        let _ = tokio::fs::create_dir_all(&mattes_root).await;

        let mut result = Ok(());
        let n = spans.len().max(1) as f64;
        for (i, &(a, b)) in spans.iter().enumerate() {
            if let Some(cb) = progress {
                cb((i as f64) / n);
            }
            let matte_start = (a - pad).max(0.0);
            let matte_end = (b + pad).min(duration_s.max(matte_start + 0.5));
            let with_title = title_span.is_some_and(|(ts, te)| ts < b && te > a);
            let with_captions = caption_behind
                && caption_spans.iter().any(|&(cs, ce)| cs < b && ce > a);

            let matte_fingerprint = deterministic_hash_hex(&[
                b"matte-v4-rotoedge",
                matte_base_seed.as_bytes(),
                format!(
                    "{video_start_abs_s:.3}|{matte_start:.3}|{matte_end:.3}|{}x{}|{draft}",
                    size.0, size.1
                )
                .as_bytes(),
            ]);
            let matte_dir = mattes_root.join(&matte_fingerprint);
            let (matte, persist_cached) = self
                .request_person_matte_cached(seg_video, matte_start, matte_end, &matte_dir, draft)
                .await;

            let ass_path = video.with_extension(format!("behind{i}.ass"));
            let ass_file = {
                let mut doc = String::new();
                if let (Some(t), true) = (&title, with_title) {
                    doc = clipforge_media::behind_text::behind_ass(t, size.0, size.1, matte.and_then(|m| m.2));
                }
                if with_captions {
                    if let Some(cap) = &caption_doc {
                        // Filter HANYA Dialogue pada span `[a, b]` ini agar iterasi span lain tidak
                        // membakar ulang teks di luar rentang matte dan menimpa wajah pembicara!
                        let span_cap = clipforge_media::behind_text::filter_ass_dialogues_in_span(cap, a, b);
                        if !span_cap.is_empty() {
                            doc = if doc.is_empty() {
                                span_cap
                            } else {
                                clipforge_media::behind_text::merge_ass_docs(&doc, &span_cap)
                            };
                        }
                    }
                }
                if doc.is_empty() {
                    None
                } else {
                    tokio::fs::write(&ass_path, doc).await?;
                    Some(ass_path.as_path())
                }
            };

            // Tanpa mask: teks tetap bisa dibakar; media behind tetap di atas orang (fallback).
            let res = if matte.is_none() && ass_file.is_none() {
                Ok(())
            } else {
                FfmpegMedia::composite_behind(
                    video,
                    clean,
                    ass_file,
                    matte.map(|(start, fps, _)| (matte_dir.as_path(), start, fps)),
                    true,
                )
                .await
            };
            if !persist_cached {
                let _ = tokio::fs::remove_dir_all(&matte_dir).await;
            }
            let _ = tokio::fs::remove_file(&ass_path).await;
            info!(
                "Layer belakang subjek {:.2}-{:.2}s (title={} caption_behind={} media_behind={} mask={}): {:?}",
                matte_start,
                matte_end,
                if with_title { title.as_ref().map(|t| t.word.as_str()).unwrap_or("-") } else { "-" },
                with_captions,
                media_spans.iter().any(|&(ma, mb)| ma < b && mb > a),
                matte.is_some(),
                res.as_ref().err()
            );
            if res.is_err() {
                result = res;
            }
        }
        if let Some(cb) = progress {
            cb(1.0);
        }
        result
    }

    /// Mask orang persisten berbasis sidik jari base-video (menghemat tulis SSD & sidecar pada edit teks/efek).
    async fn request_person_matte_cached(
        &self,
        video: &Path,
        start_s: f64,
        end_s: f64,
        cache_dir: &Path,
        draft: bool,
    ) -> (Option<(f64, f64, Option<f64>)>, bool) {
        let persist_enabled = clipforge_core::feature_flags().matte_disk_cache;
        if persist_enabled {
            let meta_path = cache_dir.join("meta.json");
            if let Ok(bytes) = tokio::fs::read(&meta_path).await {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    let has_frames = std::fs::read_dir(cache_dir)
                        .map(|d| {
                            d.filter_map(Result::ok).any(|e| {
                                e.path()
                                    .extension()
                                    .and_then(|x| x.to_str())
                                    .is_some_and(|ext| ext == "pgm" || ext == "png")
                            })
                        })
                        .unwrap_or(false);
                    if has_frames {
                        if let (Some(start), Some(fps)) = (
                            v.get("start").and_then(|x| x.as_f64()),
                            v.get("fps").and_then(|x| x.as_f64()),
                        ) {
                            let top = v.get("top").and_then(|x| x.as_f64());
                            // Touch meta.json for LRU freshness
                            let _ = tokio::fs::write(&meta_path, &bytes).await;
                            tracing::info!(
                                target: "clipforge::perf",
                                operation = "person_matte",
                                matte_cache_hit = true,
                                "[PERF]"
                            );
                            return (Some((start, fps, top)), true);
                        }
                    }
                }
            }
        }

        let tmp_dir = if persist_enabled {
            cache_dir.with_extension("tmp")
        } else {
            cache_dir.to_path_buf()
        };
        let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
        let _ = tokio::fs::create_dir_all(&tmp_dir).await;
        let matte = self
            .request_person_matte(video, start_s, end_s, &tmp_dir, draft)
            .await;
        let Some((start, fps, top)) = matte else {
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            return (None, false);
        };
        if !persist_enabled {
            return (Some((start, fps, top)), false);
        }

        let meta_bytes = serde_json::to_vec(&serde_json::json!({
            "start": start,
            "fps": fps,
            "top": top,
        }))
        .unwrap_or_default();
        let _ = tokio::fs::write(tmp_dir.join("meta.json"), meta_bytes).await;
        let _ = tokio::fs::remove_dir_all(cache_dir).await;
        if tokio::fs::rename(&tmp_dir, cache_dir).await.is_ok() {
            tracing::info!(
                target: "clipforge::perf",
                operation = "person_matte",
                matte_cache_hit = false,
                "[PERF]"
            );
            (Some((start, fps, top)), true)
        } else {
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            (None, false)
        }
    }

    /// Mask orang per frame dari sidecar ke `out_dir`. `Some((detik awal, fps, top kepala))`.
    async fn request_person_matte(
        &self,
        video: &Path,
        start_s: f64,
        end_s: f64,
        out_dir: &Path,
        draft: bool,
    ) -> Option<(f64, f64, Option<f64>)> {
        let url = format!("{}/v1/person-matte", self.config.sidecar_url.trim_end_matches('/'));
        static MATTE_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
        let client = MATTE_CLIENT.get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(5))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new())
        });
        // Mode kedua: potong segmen, unggah ke worker Colab, unduh mask ke
        // out_dir. start_frame hasil remote relatif segmen, jadi start
        // digeser +start_s agar sama seperti hasil sidecar lokal.
        if self.config.remote_worker {
            let segment = match remote_worker::extract_segment(video, start_s, end_s, "matte").await {
                Ok(seg) => seg,
                Err(e) => {
                    warn!("{e}");
                    return None;
                }
            };
            let fields = vec![
                ("start_s".to_string(), "0".to_string()),
                ("end_s".to_string(), format!("{:.3}", (end_s - start_s).max(0.1))),
                ("draft".to_string(), draft.to_string()),
            ];
            let remote = remote_worker::post_remote_file(
                client,
                &self.config,
                "person-matte",
                &segment,
                &fields,
                std::time::Duration::from_secs(if draft { 300 } else { 1800 }),
            )
            .await;
            let _ = tokio::fs::remove_file(&segment).await;
            let body = match remote {
                Ok(b) => b,
                Err(e) => {
                    warn!("Mask orang dari worker Colab gagal: {e}");
                    return None;
                }
            };
            if let Err(e) =
                remote_worker::download_result_files(client, &self.config, &body, out_dir).await
            {
                warn!("Unduh mask dari worker Colab gagal: {e}");
                return None;
            }
            let fps = body.get("fps")?.as_f64().filter(|f| *f > 1.0)?;
            let start = body.get("start_frame")?.as_f64()? / fps + start_s;
            return Some((start, fps, body.get("top").and_then(|v| v.as_f64())));
        }
        let res = client
            .post(&url)
            .header("X-Sidecar-Token", &self.config.sidecar_token)
            .timeout(std::time::Duration::from_secs(if draft { 120 } else { 900 }))
            .json(&serde_json::json!({
                "video_path": video.to_string_lossy(),
                "start_s": start_s,
                "end_s": end_s,
                "output_dir": out_dir.to_string_lossy(),
                "draft": draft,
            }))
            .send()
            .await;
        match res {
            Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok().and_then(|b| {
                let fps = b.get("fps")?.as_f64().filter(|f| *f > 1.0)?;
                let start = b.get("start_frame")?.as_f64()? / fps;
                Some((start, fps, b.get("top").and_then(|v| v.as_f64())))
            }),
            Ok(r) => {
                let status = r.status();
                warn!("Mask orang dari sidecar gagal ({}): {}", status, r.text().await.unwrap_or_default());
                None
            }
            Err(e) => {
                warn!("Sidecar mask orang tidak terjangkau: {}", e);
                None
            }
        }
    }

    /// Track wajah klip dari sidecar (`/v1/faces`), di-cache di RAM (LRU 32) + disk per klip & rentang. `None` bila gagal.
    async fn fetch_face_track(
        &self,
        clip_id: Uuid,
        video_path: &Path,
        start_s: f64,
        end_s: f64,
    ) -> Option<FaceTrack> {
        static FACE_MEM: std::sync::LazyLock<
            std::sync::Mutex<Vec<(String, FaceTrack)>>,
        > = std::sync::LazyLock::new(Default::default);
        let mem_key = format!(
            "{}_{}_{}",
            clip_id,
            (start_s * 1000.0).round() as i64,
            (end_s * 1000.0).round() as i64
        );
        if let Ok(mut guard) = FACE_MEM.lock() {
            if let Some(pos) = guard.iter().position(|(k, _)| k == &mem_key) {
                let entry = guard.remove(pos);
                let hit = entry.1.clone();
                guard.push(entry);
                return Some(hit);
            }
        }
        let cache_dir = self.config.work_dir.join("faces");
        let cache_path = cache_dir.join(format!("{mem_key}_v9.json"));
        if let Ok(bytes) = tokio::fs::read(&cache_path).await {
            if let Ok(track) = serde_json::from_slice::<FaceTrack>(&bytes) {
                if let Ok(mut guard) = FACE_MEM.lock() {
                    if guard.len() >= 32 {
                        guard.remove(0);
                    }
                    guard.push((mem_key, track.clone()));
                }
                return Some(track);
            }
        }

        let url = format!("{}/v1/faces", self.config.sidecar_url.trim_end_matches('/'));
        static FACES_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
        let client = FACES_CLIENT.get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(5))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new())
        });
        // Mode kedua: unggah segmen klip saja; timestamp hasil remote
        // relatif segmen, digeser +start_s sebelum parsing di bawah
        // (parser mengurangi start_s seperti hasil sidecar lokal).
        let body: serde_json::Value = if self.config.remote_worker {
            let segment =
                match remote_worker::extract_segment(video_path, start_s, end_s, "faces").await {
                    Ok(seg) => seg,
                    Err(e) => {
                        warn!("{e}");
                        return None;
                    }
                };
            let fields = vec![
                ("start".to_string(), "0".to_string()),
                ("end".to_string(), format!("{:.3}", (end_s - start_s).max(0.1))),
                ("fps".to_string(), "3.0".to_string()),
            ];
            let remote = remote_worker::post_remote_file(
                client,
                &self.config,
                "faces",
                &segment,
                &fields,
                std::time::Duration::from_secs(600),
            )
            .await;
            let _ = tokio::fs::remove_file(&segment).await;
            match remote {
                Ok(mut b) => {
                    for key in ["boxes", "second"] {
                        if let Some(arr) = b.get_mut(key).and_then(|v| v.as_array_mut()) {
                            for item in arr.iter_mut() {
                                if let Some(t) = item.get("t").and_then(|v| v.as_f64()) {
                                    item["t"] = serde_json::json!(t + start_s);
                                }
                            }
                        }
                    }
                    if let Some(cuts) = b.get_mut("shot_cuts").and_then(|v| v.as_array_mut()) {
                        for c in cuts.iter_mut() {
                            if let Some(t) = c.as_f64() {
                                *c = serde_json::json!(t + start_s);
                            }
                        }
                    }
                    b
                }
                Err(e) => {
                    warn!("Face tracking worker Colab gagal: {e}");
                    return None;
                }
            }
        } else {
            let res = client
                .post(&url)
                .header("X-Sidecar-Token", &self.config.sidecar_token)
                .timeout(std::time::Duration::from_secs(120))
                .json(&serde_json::json!({
                    "video_path": video_path.to_string_lossy(),
                    "start": start_s,
                    "end": end_s,
                    "fps": 3.0
                }))
                .send()
                .await;
            match res {
                Ok(r) if r.status().is_success() => r.json().await.ok()?,
                Ok(r) => {
                    warn!("Face tracking sidecar returned {}", r.status());
                    return None;
                }
                Err(e) => {
                    warn!("Face tracking sidecar unreachable: {}", e);
                    return None;
                }
            }
        };
        let parse = |key: &str| -> Vec<FaceSample> {
            body.get(key)
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|b| {
                            let t = b.get("t")?.as_f64()?;
                            let x = b.get("x")?.as_f64()?;
                            let y = b.get("y")?.as_f64()?;
                            let w = b.get("w")?.as_f64()?;
                            let h = b.get("h")?.as_f64()?;
                            Some(FaceSample {
                                t: (t - start_s).max(0.0),
                                cx: (x + w / 2.0).clamp(0.0, 1.0),
                                cy: (y + h / 2.0).clamp(0.0, 1.0),
                                w: w.clamp(0.0, 1.0),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let samples = parse("boxes");
        if samples.is_empty() {
            return None;
        }
        let shot_cuts: Vec<f64> = body
            .get("shot_cuts")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_f64())
                    .map(|t| t - start_s)
                    .filter(|&t| t.is_finite() && t > 0.05)
                    .collect()
            })
            .unwrap_or_default();
        let track = FaceTrack { samples, second: parse("second"), shot_cuts };
        if tokio::fs::create_dir_all(&cache_dir).await.is_ok() {
            if let Ok(json) = serde_json::to_vec(&track) {
                let _ = tokio::fs::write(&cache_path, json).await;
            }
        }
        Some(track)
    }

    /// Posisi teks motion: atur-an pengguna dari `edit_spec.text_layout` plus garis dagu dari track wajah.
    async fn text_layout_for(
        &self,
        raw_edit_spec: &serde_json::Value,
        motion_spec: &serde_json::Value,
        face: Option<&FaceTrack>,
        video_path: &Path,
        clip_range: (f64, f64),
    ) -> TextLayout {
        let src = match face {
            Some(_) => FfmpegMedia::probe_dimensions(video_path).await.ok(),
            None => None,
        };
        TextLayout::from_edit_spec(raw_edit_spec)
            .with_face(face, src, Some(motion_spec))
            .with_broll(raw_edit_spec, clip_range.0, clip_range.1 - clip_range.0)
    }

    /// Semua teks motion klip (caption lockup, judul hook, teks scene) beserta posisi efektifnya,
    /// untuk lapisan drag & resize di editor.
    pub async fn clip_text_layout(&self, clip_id: Uuid) -> Result<serde_json::Value, CoreError> {
        let row = sqlx::query(
            r#"
            SELECT c.start_s::float8 as start_s, c.end_s::float8 as end_s,
                   c.edit_spec, c.motion_spec, s.path as source_path, s.proxy_video_path
            FROM clips c
            JOIN sources s ON s.id = c.source_id
            WHERE c.id = $1
            "#,
        )
        .bind(clip_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CoreError::ExternalService(format!("Failed to fetch clip: {}", e)))?;
        let start_s: f64 = row.get("start_s");
        let end_s: f64 = row.get("end_s");
        let source_path: String = row.get("source_path");
        let proxy: Option<String> = row.get("proxy_video_path");
        let edit_spec: serde_json::Value = row.get("edit_spec");
        let motion_spec: serde_json::Value = row.try_get("motion_spec").unwrap_or_else(|_| serde_json::json!({}));
        let video_path = proxy.map(PathBuf::from).filter(|p| p.exists()).unwrap_or_else(|| PathBuf::from(&source_path));

        let crop_mode = resolve_crop_mode(&edit_spec, &motion_spec);
        let (w, h) = match edit_spec.get("aspect_ratio").and_then(|v| v.as_str()).unwrap_or("9:16") {
            "1:1" | "1_1" | "square" => (1080, 1080),
            "16:9" | "16_9" | "landscape" => (1920, 1080),
            _ => (1080, 1920),
        };

        let (pages, overrides) = match self.get_clip_captions(clip_id).await {
            Ok((pages, _, spec)) => (pages, spec.overrides),
            Err(_) => (Vec::new(), Vec::new()),
        };
        let show_captions = edit_spec.get("show_captions").and_then(|v| v.as_bool()).unwrap_or(true);
        let words = words_from_pages(&pages);
        let fixed_spec = self.motion_spec_with_word_fixes(clip_id, &motion_spec, &overrides).await;
        let scene = resolve_motion_spec(&fixed_spec, &words).map(|p| build_motion_scene(&p, w, h, &words));
        let face = if BaseFill::from_crop_mode(&crop_mode).follows_face() {
            self.fetch_face_track(clip_id, &video_path, start_s, end_s).await
        } else {
            None
        };
        // Pakai fixed_spec agar Live/Editor text-layout ikut koreksi transkrip (bukan KALIMAT lama).
        let layout = self.text_layout_for(&edit_spec, &fixed_spec, face.as_ref(), &video_path, (start_s, end_s)).await;
        let has_lockup = clipforge_media::caption_lockup::lockup_style(Some(&fixed_spec)).is_some();
        let caption_pages: &[CaptionPage] = if show_captions || has_lockup { &pages } else { &[] };
        Ok(describe_text_layout(
            caption_pages,
            Some(&fixed_spec),
            scene.as_ref(),
            &layout,
            |mid_s| scene.as_ref().is_some_and(|s| s.caption_muted_at((mid_s * 1000.0) as u32)),
            w,
            h,
        ))
    }

    /// `motion_spec` dengan koreksi kata transkrip (edit satu/multi-kata, sisipan, maupun hapus kata)
    /// diterapkan ke teks motion (`hook_title`, `beats`, `emphasis_words`, `layers`).
    async fn motion_spec_with_word_fixes(
        &self,
        clip_id: Uuid,
        motion_spec: &serde_json::Value,
        overrides: &[clipforge_media::caption::CaptionOverride],
    ) -> serde_json::Value {
        let edits: Vec<(i32, &str)> = overrides
            .iter()
            .filter(|o| o.after_idx.is_none() && o.delete != Some(true))
            .filter_map(|o| Some((o.idx?, o.text.as_deref()?)))
            .collect();
        let deletes: Vec<i32> = overrides
            .iter()
            .filter(|o| o.after_idx.is_none() && o.delete == Some(true))
            .filter_map(|o| o.idx)
            .collect();
        let insertions: Vec<(i32, &str)> = overrides
            .iter()
            .filter(|o| o.after_idx.is_some() && o.delete != Some(true))
            .filter_map(|o| {
                let text = o.text.as_deref()?.trim();
                (!text.is_empty()).then_some((o.after_idx?, text))
            })
            .collect();
        let mut spec = motion_spec.clone();
        if edits.is_empty() && deletes.is_empty() && insertions.is_empty() {
            return spec;
        }
        let rows = sqlx::query(
            "SELECT t.idx, t.word FROM transcript_words t JOIN clips c ON c.source_id = t.source_id \
             WHERE c.id = $1 AND t.end_s > c.start_s AND t.start_s < c.end_s ORDER BY t.idx ASC",
        )
        .bind(clip_id)
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();
        let ordered: Vec<(i32, String)> = rows
            .into_iter()
            .map(|r| (r.get("idx"), r.get("word")))
            .collect();
        let orig: std::collections::HashMap<i32, String> = ordered.iter().cloned().collect();
        let core = |s: &str| {
            s.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '\'' && c != '-')
                .trim()
                .to_string()
        };
        let mut fixes: Vec<(String, String)> = edits
            .iter()
            .filter_map(|(i, text)| {
                let (from, to) = (core(orig.get(i)?), core(text));
                (!from.is_empty()
                    && !to.is_empty()
                    && from.to_lowercase() != to.to_lowercase())
                .then_some((from, to))
            })
            .collect();
        // Hapus kata: ganti ke string kosong agar hilang dari hook_title / lockup / emphasis.
        for i in &deletes {
            let from = core(orig.get(i).map(String::as_str).unwrap_or(""));
            if !from.is_empty() {
                fixes.push((from, String::new()));
            }
        }
        let mut phrase_fixes: Vec<(String, String)> = Vec::new();
        if !insertions.is_empty() {
            let mut grouped: std::collections::BTreeMap<i32, Vec<&str>> = Default::default();
            for (after_idx, txt) in insertions {
                grouped.entry(after_idx).or_default().push(txt);
            }
            for (after_idx, parts) in grouped {
                let ins_joined = parts.join(" ");
                let Some(pos) = ordered.iter().position(|(idx, _)| *idx == after_idx) else {
                    continue;
                };
                let anchor_orig = core(&ordered[pos].1);
                let anchor = edits
                    .iter()
                    .find(|(idx, _)| *idx == after_idx)
                    .map(|(_, t)| core(t))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| anchor_orig.clone());
                if anchor.is_empty() {
                    continue;
                }
                if pos + 1 < ordered.len() {
                    let next_w = core(&ordered[pos + 1].1);
                    if !next_w.is_empty() {
                        phrase_fixes.push((
                            format!("{anchor} {next_w}"),
                            format!("{anchor} {ins_joined} {next_w}"),
                        ));
                    }
                }
                if pos > 0 {
                    let prev_w = core(&ordered[pos - 1].1);
                    if !prev_w.is_empty() {
                        phrase_fixes.push((
                            format!("{prev_w} {anchor}"),
                            format!("{prev_w} {anchor} {ins_joined}"),
                        ));
                    }
                }
                if ordered.len() == 1 {
                    fixes.push((anchor_orig, format!("{anchor} {ins_joined}")));
                }
            }
        }
        if !fixes.is_empty() || !phrase_fixes.is_empty() {
            apply_word_and_phrase_fixes(&mut spec, &fixes, &phrase_fixes);
        }
        spec
    }

    /// Siapkan plan motion ter-resolve, scene motion graphics, ASS (caption opsional + motion + overlay
    /// teks pengguna), dan track wajah untuk satu render.
    #[allow(clippy::too_many_arguments)]
    async fn prepare_motion_render(
        &self,
        clip_id: Uuid,
        video_path: &Path,
        start_s: f64,
        end_s: f64,
        crop_mode: &str,
        motion_spec: &serde_json::Value,
        raw_edit_spec: &serde_json::Value,
        show_captions: bool,
        target_w: u32,
        target_h: u32,
        ass_path: &Path,
    ) -> Result<PreparedMotion, CoreError> {
        let captions = self.get_clip_captions(clip_id).await;
        let (pages, preset, edit_spec) = match captions {
            Ok(c) => c,
            Err(e) if !show_captions => {
                warn!("Captions unavailable for clip {} ({}), motion uses no word timing", clip_id, e);
                (Vec::new(), get_builtin_preset("clean_minimal"), CaptionEditSpec::default())
            }
            Err(e) => return Err(e),
        };
        let words = words_from_pages(&pages);
        // Koreksi transkrip harus masuk ke teks lockup/kinetic + ASS bake.
        let fixed_spec = self.motion_spec_with_word_fixes(clip_id, motion_spec, &edit_spec.overrides).await;
        let plan = resolve_motion_spec(&fixed_spec, &words);
        let mut scene = plan
            .as_ref()
            .map(|p| build_motion_scene(p, target_w, target_h, &words));
        let overlays = parse_user_overlays(raw_edit_spec);

        let face = if BaseFill::from_crop_mode(&crop_mode).follows_face() {
            self.fetch_face_track(clip_id, video_path, start_s, end_s).await
        } else {
            None
        };
        let layout = self.text_layout_for(raw_edit_spec, &fixed_spec, face.as_ref(), video_path, (start_s, end_s)).await;
        if let Some(s) = scene.as_mut() {
            layout.apply_scene(s);
        }

        // Tipografi lockup (Word Stack / Kinetik / dll.) = transcript inti motion plan.
        // Jangan kosongkan pages hanya karena track caption timeline `show_captions=false`
        // — Preview memaksa with_captions=true, export harus sama.
        let has_lockup = clipforge_media::caption_lockup::lockup_style(Some(&fixed_spec)).is_some();
        let caption_pages: &[CaptionPage] = if show_captions || has_lockup {
            &pages
        } else {
            &[]
        };
        let has_ass_content = !caption_pages.is_empty()
            || !overlays.is_empty()
            || scene.as_ref().is_some_and(|s| !s.texts.is_empty() || !s.shapes.is_empty() || !s.flashes.is_empty());
        let ass_written = if has_ass_content {
            let ass = generate_ass_full(
                caption_pages,
                &preset,
                Some(&edit_spec),
                target_w,
                target_h,
                None,
                Some(&fixed_spec),
                scene.as_ref(),
                &overlays,
                &layout,
            );
            let unchanged = tokio::fs::read_to_string(ass_path)
                .await
                .is_ok_and(|existing| existing == ass);
            if !unchanged {
                tokio::fs::write(ass_path, ass).await?;
            }
            true
        } else {
            false
        };
        // Caption di belakang subjek: dokumen ASS terpisah (bukan burn di video orang).
        let behind_captions_ass = match generate_caption_behind_ass(
            caption_pages,
            Some(&fixed_spec),
            scene.as_ref(),
            &layout,
            target_w,
            target_h,
        ) {
            Some(doc) => {
                let path = ass_path.with_extension("behind_captions.ass");
                let unchanged = tokio::fs::read_to_string(&path)
                    .await
                    .is_ok_and(|existing| existing == doc);
                if !unchanged {
                    tokio::fs::write(&path, doc).await?;
                }
                Some(path)
            }
            None => None,
        };

        let mut effects = TimedEffect::from_style_grade(motion_spec, end_s - start_s);
        let mut face_bias_schedule = Vec::new();
        // Build layouts: calm = pan+flash tiap cut; Grid 2 = flash jarang via cut_flash_every.
        if let Some(style) = clipforge_media::caption_lockup::lockup_style(Some(&fixed_spec)) {
            let end_fade_ms = style.effective_end_fade_ms();
            if end_fade_ms > 0 {
                let clip_dur = (end_s - start_s).max(0.1);
                let fade_d = (end_fade_ms as f64 / 1000.0).min(clip_dur * 0.5);
                effects.push(TimedEffect {
                    preset: "end_fade_to_black".into(),
                    intensity: style.effective_black_tail_ms() as f64 / 1000.0,
                    start_s: (clip_dur - fade_d).max(0.0),
                    end_s: clip_dur,
                });
            }
            let strength = style.grade.text_side_shadow as f64;
            let calm = style.uses_calm_text_motion();
            let cut_flash_every = style.cut_flash_every();
            let want_build_cam = style.typography.layout == "build" && !caption_pages.is_empty();
            if want_build_cam && (calm || cut_flash_every > 0 || strength > 0.01) {
                let hits = clipforge_media::transform::hit_ranges(&fixed_spec);
                let cards = clipforge_media::transform::card_ranges(&fixed_spec);
                let muted = |mid_s: f64| scene.as_ref().is_some_and(|s| s.caption_muted_at((mid_s * 1000.0) as u32));
                let crossfade = if calm {
                    clipforge_media::caption_build::CALM_CROSSFADE_S
                } else {
                    0.0
                };
                let stanzas = if calm {
                    clipforge_media::caption_build::plan_stanzas_calm(
                        caption_pages,
                        &hits,
                        &cards,
                        &layout.broll,
                        muted,
                        crossfade,
                    )
                } else {
                    clipforge_media::caption_build::plan_stanzas(
                        caption_pages,
                        &hits,
                        &cards,
                        &layout.broll,
                        muted,
                        crossfade,
                    )
                };
                let face_cx = face.as_ref().and_then(clipforge_media::transform::face_cx_median)
                    .or(layout.face_cx);
                let sides = clipforge_media::caption_build::assign_stanza_sides_with_face(
                    &stanzas,
                    style.typography.align.as_str(),
                    false,
                    face_cx,
                    &layout.face_samples,
                );
                let cut_times: Vec<f64> = plan
                    .as_ref()
                    .map(|p| {
                        p.beats
                            .iter()
                            .filter(|b| b.beat_id.starts_with("cut_"))
                            .map(|b| b.start_ms as f64 / 1000.0)
                            .filter(|&t| t > 0.25)
                            .collect()
                    })
                    .unwrap_or_default();
                if calm {
                    let cam = clipforge_media::camera_director::plan_camera(
                        &stanzas,
                        &sides,
                        &cut_times,
                        face.as_ref(),
                    );
                    face_bias_schedule = cam.pan;
                    let is_flash_blur_v2 = style.id == "podcast_flash_blur_v2";
                    let warm_every = if cut_flash_every > 0 {
                        (cut_flash_every as usize).max(2)
                    } else {
                        3
                    };
                    let cam_cuts = face
                        .as_ref()
                        .map(|f| f.camera_cut_times())
                        .unwrap_or_default();
                    if is_flash_blur_v2 {
                        // Flash Blur V2: hindari blink putih datar (`cut_flash`); pakai defocus lensa
                        // + film-burn hangat di pergantian kamera (atau fallback ke momen cut stanza).
                        let cut_points = if !cam_cuts.is_empty() {
                            &cam_cuts
                        } else {
                            &cam.flashes
                        };
                        if !cut_points.is_empty() {
                            effects = TimedEffect::with_camera_cut_flash_blurs(
                                effects,
                                cut_points,
                                end_s - start_s,
                                warm_every,
                            );
                        }
                    } else {
                        if !cam.flashes.is_empty() {
                            effects = TimedEffect::with_cut_flashes(
                                effects,
                                &cam.flashes,
                                end_s - start_s,
                            );
                        }
                        if !cam_cuts.is_empty() {
                            effects = TimedEffect::with_camera_cut_flash_blurs(
                                effects,
                                &cam_cuts,
                                end_s - start_s,
                                warm_every,
                            );
                        }
                    }
                } else if cut_flash_every > 0 {
                    // Grid 2+: flash putih hanya saat pergantian pembicara/kamera nyata (`camera_cut_times`),
                    // BUKAN pada beat timer sintetis (`cut_times`) yang terasa random di tengah kalimat.
                    let cam_cuts = face
                        .as_ref()
                        .map(|f| f.camera_cut_times())
                        .unwrap_or_default();
                    if !cam_cuts.is_empty() {
                        effects = TimedEffect::with_cut_flashes_thinned(
                            effects,
                            &cam_cuts,
                            end_s - start_s,
                            1,
                            0.60,
                        );
                    }
                }
                if strength > 0.01 {
                    let windows = clipforge_media::caption_build::shadow_windows_with_face(
                        &stanzas,
                        style.typography.align.as_str(),
                        face_cx,
                        &layout.face_samples,
                    );
                    effects = TimedEffect::with_text_side_shadow_pulses(effects, &windows, strength);
                    let bottom_windows = clipforge_media::caption_build::bottom_shadow_windows_with_face(
                        &stanzas,
                        style.typography.align.as_str(),
                        face_cx,
                        &layout.face_samples,
                    );
                    if !bottom_windows.is_empty() {
                        effects = TimedEffect::with_text_bottom_shadow_pulses(
                            effects,
                            &bottom_windows,
                            strength * 0.85,
                        );
                    }
                }
            } else if style.effects.hit_style == "film_burn_35mm" {
                // Crimson Cinema 16:9 & Full: 35mm Film-Burn Light Leak 9 frame pada pergantian pembicara
                // + titik klimaks (~72% durasi klip), diikuti babak penutup Hitam-Putih (B&W) dramatis.
                let clip_dur = (end_s - start_s).max(0.1);
                let cam_cuts = face
                    .as_ref()
                    .map(|f| f.camera_cut_times())
                    .unwrap_or_default();
                let mut burn_points: Vec<f64> = if cam_cuts.len() >= 2 {
                    cam_cuts
                        .iter()
                        .copied()
                        .enumerate()
                        .filter(|(i, _)| (i + 1) % 2 == 0)
                        .map(|(_, t)| t)
                        .collect()
                } else {
                    Vec::new()
                };
                // Pastikan selalu ada 1 transisi film-burn klimaks menuju babak B&W (~72% durasi, atau cut terdekat 62%..82%).
                let target_climax = clip_dur * 0.72;
                let climax_t = cam_cuts
                    .iter()
                    .copied()
                    .filter(|&t| t >= clip_dur * 0.58 && t <= clip_dur * 0.84)
                    .min_by(|a, b| {
                        (a - target_climax)
                            .abs()
                            .partial_cmp(&(b - target_climax).abs())
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .unwrap_or(target_climax);
                if climax_t > 1.8 && climax_t < clip_dur - 1.2 {
                    if burn_points.iter().all(|&t| (t - climax_t).abs() >= 2.2) {
                        burn_points.push(climax_t);
                    }
                    burn_points.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    effects = TimedEffect::with_film_burn_35mm(effects, &burn_points, clip_dur, 1);
                    effects = TimedEffect::with_bw_climax(effects, climax_t, clip_dur);
                } else if !burn_points.is_empty() {
                    effects = TimedEffect::with_film_burn_35mm(effects, &burn_points, clip_dur, 1);
                }
                // Versi Full 9:16 (`crimson_cinema_full`): beri scrim gradasi bawah halus agar
                // teks poster Anton Putih & Merah Crimson tetap tegas kontras di atas baju/meja terang.
                if style.camera.framing.as_deref() != Some("card_16x9") {
                    effects = TimedEffect::with_text_bottom_shadow_pulses(
                        effects,
                        &[(0.0, clip_dur)],
                        0.66,
                    );
                }
            } else if style.effects.hit_style == "flash_yellow" {
                // Pasang yellow flash HANYA saat pembicara aktif benar-benar berganti
                // (bukan fallback timer beat_cuts random & bukan ping-pong 1–3 frame co-host).
                let speaker_cuts = face
                    .as_ref()
                    .map(|f| f.speaker_change_times())
                    .unwrap_or_default();
                if !speaker_cuts.is_empty() {
                    effects = TimedEffect::with_yellow_cut_flashes(
                        effects,
                        &speaker_cuts,
                        end_s - start_s,
                        1,
                    );
                }
            }
        }
        effects.extend(TimedEffect::from_edit_spec(raw_edit_spec, start_s, end_s - start_s));
        let media_dir = self.config.work_dir.join("media").join(clip_id.to_string());
        let mut media = MediaOverlay::from_edit_spec(raw_edit_spec, &media_dir, start_s, end_s - start_s);
        media.retain(|m| {
            let ok = m.path.is_file();
            if !ok {
                warn!("Media timeline {:?} tidak ditemukan, dilewati", m.path);
            }
            ok
        });
        info!(
            "Motion prep clip {}: plan={} scene_texts={} scene_images={} overlays={} face_samples={} effects={} media={}",
            clip_id,
            plan.as_ref().map(|p| p.beats.len()).unwrap_or(0),
            scene.as_ref().map(|s| s.texts.len()).unwrap_or(0),
            scene.as_ref().map(|s| s.images.len()).unwrap_or(0),
            overlays.len(),
            face.as_ref().map(|f| f.samples.len()).unwrap_or(0),
            effects.len(),
            media.len()
        );
        let reframe_spec = if !is_gaming_composition_active(raw_edit_spec) {
            if let Some(list) = raw_edit_spec.get("reframe").and_then(|v| v.as_array()) {
                let manual_ranges: Vec<(i64, i64)> = list
                    .iter()
                    .filter(|seg| {
                        !seg.get("id")
                            .and_then(|v| v.as_str())
                            .is_some_and(|id| id.starts_with("gme_"))
                    })
                    .filter_map(|seg| Some((seg.get("start_ms")?.as_i64()?, seg.get("end_ms")?.as_i64()?)))
                    .collect();
                if manual_ranges.is_empty() {
                    None
                } else {
                    let filtered: Vec<serde_json::Value> = list
                        .iter()
                        .filter(|seg| {
                            let is_gme = seg
                                .get("id")
                                .and_then(|v| v.as_str())
                                .is_some_and(|id| id.starts_with("gme_"));
                            if !is_gme {
                                return true;
                            }
                            let (Some(s), Some(e)) = (
                                seg.get("start_ms").and_then(|v| v.as_i64()),
                                seg.get("end_ms").and_then(|v| v.as_i64()),
                            ) else {
                                return true;
                            };
                            !manual_ranges.iter().any(|&(ms, me)| ms < e && me > s)
                        })
                        .cloned()
                        .collect();
                    let mut cloned = raw_edit_spec.clone();
                    if let Some(obj) = cloned.as_object_mut() {
                        obj.insert("reframe".to_string(), serde_json::Value::Array(filtered));
                    }
                    Some(cloned)
                }
            } else {
                None
            }
        } else {
            None
        };
        let mut angles = ManualAngle::from_edit_spec(
            reframe_spec.as_ref().unwrap_or(raw_edit_spec),
            start_s,
            end_s - start_s,
        );
        // Live gaming selalu split; bake harus sama di celah tanpa angle `layout: split`.
        ensure_gaming_split_angles(
            &mut angles,
            raw_edit_spec,
            (end_s - start_s).max(0.1),
        );
        let crop_mode_log = raw_edit_spec
            .get("crop_mode")
            .and_then(|v| v.as_str())
            .unwrap_or(crop_mode);
        info!(
            "prep clip {clip_id}: crop_mode={} angles={} split_angles={} cold_open={:?} hook_footage={:?}",
            crop_mode_log,
            angles.len(),
            angles.iter().filter(|a| a.split.is_some()).count(),
            raw_edit_spec.get("cold_open"),
            raw_edit_spec.get("hook_footage"),
        );
        let timeline_sfx = TimelineSfx::from_edit_spec(raw_edit_spec, start_s, end_s - start_s);
        Ok(PreparedMotion {
            plan,
            scene,
            face,
            effects,
            media,
            timeline_sfx,
            angles,
            ass_written,
            behind_captions_ass,
            face_bias_schedule,
            fixed_spec,
        })
    }

    /// Render Gaming Motion Engine (`gaming_composition_render`) lalu kompositkan
    /// watermark, media overlay, caption ASS, hook depan, dan close footage.
    async fn render_gme_with_overlays(
        &self,
        clip_id: Uuid,
        source_path: &Path,
        out_tmp: &Path,
        ass_path: &Path,
        plan: &clipforge_media::gaming_composition::GamingCompositionPlan,
        quality: clipforge_media::gaming_composition_render::CompositionRenderQuality,
        start_s: f64,
        end_s: f64,
        range_start_s: f64,
        range_end_s: f64,
        crop_mode: &str,
        motion_spec: &serde_json::Value,
        raw_edit_spec: &serde_json::Value,
        with_captions: bool,
        draft: bool,
    ) -> Result<(), CoreError> {
        let (qw, qh) = quality.dimensions();
        let src_dims = FfmpegMedia::probe_dimensions(source_path)
            .await
            .unwrap_or((1280, 720));
        let gc_base_tmp = out_tmp.with_extension("gc_base.tmp.mp4");
        let _ = tokio::fs::remove_file(&gc_base_tmp).await;
        clipforge_media::gaming_composition_render::render_gaming_composition_to_file(
            source_path,
            &gc_base_tmp,
            plan,
            src_dims,
            quality,
            Some((range_start_s, range_end_s)),
            None,
        )
        .await
        .map_err(|e| CoreError::ExternalService(e.to_string()))?;

        let prepared = self
            .prepare_motion_render(
                clip_id,
                source_path,
                start_s,
                end_s,
                crop_mode,
                motion_spec,
                raw_edit_spec,
                with_captions,
                qw,
                qh,
                ass_path,
            )
            .await?;

        let _ = tokio::fs::remove_file(out_tmp).await;
        if !prepared.media.is_empty() || prepared.ass_written || !prepared.timeline_sfx.is_empty() {
            let dur = (range_end_s - range_start_s).max(0.1);
            let gc_opts = MotionRenderOptions {
                resolved: None,
                scene: None,
                face_track: None,
                time_offset_s: range_start_s - start_s,
                progress: None,
                effects: &[],
                media: &prepared.media,
                timeline_sfx: &prepared.timeline_sfx,
                base_output: None,
                clean_output: None,
                angles: &[],
                draft,
                split_face_frac: None,
                split_horizontal: false,
                split_face_first: true,
                face_bias_schedule: &[],
            };
            let overlay_res = FfmpegMedia::render_clip_with_motion(
                &gc_base_tmp,
                out_tmp,
                0.0,
                dur,
                "crop",
                qw,
                qh,
                true,
                prepared.ass_written.then_some(ass_path),
                None,
                gc_opts,
            )
            .await;
            let _ = tokio::fs::remove_file(&gc_base_tmp).await;
            overlay_res?;
        } else {
            tokio::fs::rename(&gc_base_tmp, out_tmp).await?;
        }

        if let Some(keep) = clipforge_media::transform::timeline_keep_ranges(raw_edit_spec, start_s, end_s) {
            if let Err(e) = FfmpegMedia::cut_to_ranges(out_tmp, &keep, true).await {
                let _ = tokio::fs::remove_file(out_tmp).await;
                return Err(e);
            }
        }
        self.prepend_hook_if_any(
            clip_id,
            out_tmp,
            raw_edit_spec,
            Some(source_path),
            (qw, qh),
            start_s,
        )
        .await;
        self.append_close_footage_if_any(
            clip_id,
            out_tmp,
            raw_edit_spec,
            (qw, qh),
        )
        .await;
        Ok(())
    }

    /// Mode Akurat: Render potongan pendek dengan caption terbakar untuk preview (FR-67)

    pub async fn process_preview_render(
        &self,
        clip_id: Uuid,
        range_s: Option<[f64; 2]>,
        with_captions: bool,
    ) -> Result<PathBuf, CoreError> {
        self.process_preview_render_with_progress(clip_id, range_s, with_captions, None)
            .await
    }

    pub async fn process_preview_render_with_progress(
        &self,
        clip_id: Uuid,
        range_s: Option<[f64; 2]>,
        with_captions: bool,
        progress: Option<&(dyn Fn(PreviewStage, f64) + Send + Sync)>,
    ) -> Result<PathBuf, CoreError> {
        let total_started = std::time::Instant::now();
        let cancel = preview_cancel_state(clip_id);
        let epoch = cancel.epoch.load(std::sync::atomic::Ordering::SeqCst);
        let report = |stage: PreviewStage, frac: f64| {
            if let Some(cb) = progress {
                cb(stage, frac);
            }
        };
        let lock = preview_lock(clip_id);
        let _guard = match lock.try_lock() {
            Ok(g) => g,
            Err(_) => {
                info!(
                    "Preview clip {} sedang dirender, menunggu (bisa dibatalkan)",
                    clip_id
                );
                report(PreviewStage::WaitingForResource(1), 0.0);
                loop {
                    tokio::select! {
                        g = lock.lock() => {
                            ensure_preview_not_cancelled(&cancel, epoch, clip_id)?;
                            if range_s.is_none() {
                                if let Some(path) =
                                    self.cached_preview(clip_id, with_captions).await
                                {
                                    tracing::info!(
                                        target: "clipforge::perf",
                                        operation = "motion_preview",
                                        %clip_id,
                                        cache_hit = true,
                                        total_render_ms = total_started.elapsed().as_millis() as u64,
                                        success = true,
                                        "[PERF]"
                                    );
                                    return Ok(path);
                                }
                            }
                            break g;
                        }
                        _ = cancel.notify.notified() => {
                            ensure_preview_not_cancelled(&cancel, epoch, clip_id)?;
                        }
                    }
                }
            }
        };
        ensure_preview_not_cancelled(&cancel, epoch, clip_id)?;
        clipforge_media::ensure_sufficient_disk_space(&self.config.work_dir, 256)
            .map_err(CoreError::Validation)?;
        info!("Starting preview render for clip {}", clip_id);



        let row = sqlx::query(

            r#"

            SELECT c.start_s::float8 as start_s, c.end_s::float8 as end_s,
                   c.edit_spec, c.motion_spec, s.path as source_path, s.proxy_video_path

            FROM clips c

            JOIN sources s ON s.id = c.source_id

            WHERE c.id = $1

            "#,

        )

        .bind(clip_id)

        .fetch_one(&self.pool)

        .await

        .map_err(|e| {

            CoreError::ExternalService(format!("Failed to fetch clip for preview render: {}", e))

        })?;



        let start_s: f64 = row.get("start_s");

        let end_s: f64 = row.get("end_s");

        let source_path_str: String = row.get("source_path");

        let proxy_video_path_str: Option<String> = row.get("proxy_video_path");

        let raw_edit_spec: serde_json::Value = row.get("edit_spec");
        let motion_spec: serde_json::Value = row
            .try_get("motion_spec")
            .unwrap_or_else(|_| serde_json::json!({}));

        let crop_mode = resolve_crop_mode(&raw_edit_spec, &motion_spec);



        let source_path = if let Some(p) = proxy_video_path_str.map(PathBuf::from) {

            if p.exists() {

                p

            } else {

                PathBuf::from(&source_path_str)

            }

        } else {

            PathBuf::from(&source_path_str)

        };



        let (preview_start, preview_end) = match range_s {

            Some([r_start, r_end]) => {

                let p_start = (start_s + r_start).min(end_s);

                let p_end = (start_s + r_end).min(end_s);

                if p_end > p_start {

                    (p_start, p_end)

                } else {

                    (start_s, end_s)

                }

            }

            None => (start_s, end_s),

        };



        let aspect_ratio = raw_edit_spec
            .get("aspect_ratio")
            .and_then(|v| v.as_str())
            .unwrap_or("9:16");
        let hw = clipforge_media::hardware_capabilities().await;
        let effective_profile = clipforge_media::hw_profile::effective_draft_profile(hw);
        let (target_w, target_h) =
            clipforge_media::hw_profile::draft_preview_dimensions(aspect_ratio, effective_profile);

        let previews_dir = self.config.work_dir.join("previews");

        tokio::fs::create_dir_all(&previews_dir).await?;



        let output_path = previews_dir.join(format!("{}_preview.mp4", clip_id));
        let key_path = previews_dir.join(format!("{}_preview.key", clip_id));
        let cache_key = range_s.is_none().then(|| {
            format!(
                "{}:{}",
                preview_cache_key(start_s, end_s, &raw_edit_spec, &motion_spec, with_captions),
                effective_profile.as_str()
            )
        });

        // Gaming Motion Engine: render active GamingCompositionPlan instead of legacy GRID split,
        // unless superseded by a manual Live camera edit (`gaming_composition_active == false`).
        if clipforge_core::feature_flags().gaming_motion_engine
            && is_gaming_composition_active(&raw_edit_spec)
        {
            if let Some(gc_val) = raw_edit_spec.get("gaming_composition") {
                if let Ok(plan) =
                    clipforge_media::gaming_composition::GamingCompositionPlan::parse_and_migrate(
                        gc_val,
                    )
                {
                    if !plan.segments.is_empty() && plan.validate().is_ok() {
                        let comp_rev: u64 =
                            plan.segments.iter().map(|s| s.revision).sum();
                        let active_seg = plan
                            .segments
                            .iter()
                            .find(|s| s.enabled)
                            .or_else(|| plan.segments.first());
                        let active_seg_id =
                            active_seg.map(|s| s.id.as_str()).unwrap_or("none");
                        let active_layout = active_seg
                            .map(|s| format!("{:?}", s.layout))
                            .unwrap_or_else(|| "OriginalFit".to_string());
                        let quality = if target_w <= 540 {
                            clipforge_media::gaming_composition_render::CompositionRenderQuality::PreviewLow
                        } else {
                            clipforge_media::gaming_composition_render::CompositionRenderQuality::PreviewStandard
                        };
                        let (qw, qh) = quality.dimensions();
                        info!(
                            %clip_id,
                            composition_revision = comp_rev,
                            active_segment_id = active_seg_id,
                            active_layout = %active_layout,
                            output_dimensions = ?(qw, qh),
                            renderer_selected = "gaming_composition_render",
                            "Bake preview using Gaming Motion Engine"
                        );
                        report(PreviewStage::Render, 0.25);
                        let gc_final_tmp = previews_dir.join(format!("{}_preview.tmp.mp4", clip_id));
                        let ass_path = previews_dir.join(format!("{}_preview.ass", clip_id));
                        self.render_gme_with_overlays(
                            clip_id,
                            &source_path,
                            &gc_final_tmp,
                            &ass_path,
                            &plan,
                            quality,
                            start_s,
                            end_s,
                            preview_start,
                            preview_end,
                            &crop_mode,
                            &motion_spec,
                            &raw_edit_spec,
                            with_captions,
                            true,
                        )
                        .await?;

                        validate_rendered_video(&gc_final_tmp).await?;
                        replace_file(&gc_final_tmp, &output_path).await?;

                        if let Some(key) = cache_key {
                            let _ = tokio::fs::write(&key_path, key).await;
                        }
                        report(PreviewStage::Render, 1.0);
                        return Ok(output_path);
                    }
                }
            }
        }

        let _ = tokio::fs::remove_file(&key_path).await;
        let base_path = previews_dir.join(format!("{}_preview_base.mp4", clip_id));
        let base_tmp = previews_dir.join(format!("{}_preview_base.tmp.mp4", clip_id));
        let base_key_path = previews_dir.join(format!("{}_preview_base.key", clip_id));
        // Video dasar hanya dirender ulang bila kamera/efek/media berubah (bukan saat teks digeser)
        let base_key = match range_s {
            Some(_) => None,
            None if self.cached_preview_base(clip_id).await.is_some() => None,
            None => Some(format!(
                "{}:{}",
                base_preview_cache_key(start_s, end_s, &raw_edit_spec, &motion_spec),
                effective_profile.as_str()
            )),
        };
        let output_tmp = previews_dir.join(format!("{}_preview.tmp.mp4", clip_id));



        let ass_path = previews_dir.join(format!("{}_preview.ass", clip_id));
        ensure_preview_not_cancelled(&cancel, epoch, clip_id)?;
        report(PreviewStage::Prepare, 0.0);
        let prepare_started = std::time::Instant::now();
        let prepared = self
            .prepare_motion_render(
                clip_id,
                &source_path,
                start_s,
                end_s,
                &crop_mode,
                &motion_spec,
                &raw_edit_spec,
                with_captions,
                target_w,
                target_h,
                &ass_path,
            )
            .await?;
        let prepare_motion_ms = prepare_started.elapsed().as_millis() as u64;

        ensure_preview_not_cancelled(&cancel, epoch, clip_id)?;
        report(PreviewStage::Render, 0.0);
        let render_started = std::time::Instant::now();
        let render_cb = |f: f64| report(PreviewStage::Render, f);
        let mut opts = prepared.options_with_edit(preview_start - start_s, &raw_edit_spec);
        opts.draft = true;
        if progress.is_some() {
            opts.progress = Some(&render_cb);
        }
        if base_key.is_some() {
            opts.base_output = Some(&base_tmp);
        }
        let clean_tmp = output_tmp.with_extension("clean.mp4");
        if edit_has_behind_media(&raw_edit_spec) {
            opts.clean_output = Some(&clean_tmp);
        }
        // Batalkan → drop future FFmpeg (kill_on_drop) agar idle bake baru tidak antre di belakang.
        {
            let render_fut = FfmpegMedia::render_clip_with_motion(
                &source_path,
                &output_tmp,
                preview_start,
                preview_end,
                &crop_mode,
                target_w,
                target_h,
                true,
                prepared.ass_written.then_some(ass_path.as_path()),
                Some(&prepared.fixed_spec),
                opts,
            );
            tokio::pin!(render_fut);
            loop {
                tokio::select! {
                    res = &mut render_fut => {
                        res?;
                        break;
                    }
                    _ = cancel.notify.notified() => {
                        ensure_preview_not_cancelled(&cancel, epoch, clip_id)?;
                    }
                }
            }
        }
        let base_render_ms = render_started.elapsed().as_millis() as u64;
        ensure_preview_not_cancelled(&cancel, epoch, clip_id)?;
        report(PreviewStage::Behind, 0.0);
        let behind_started = std::time::Instant::now();
        let behind_cb = |f: f64| report(PreviewStage::Behind, f);
        // hook_behind membaca hook_title dari spec ini — harus fixed_spec (bukan DB mentah).
        let behind_res = self
            .apply_behind_layers(
                &output_tmp,
                Some(&clean_tmp),
                &prepared.fixed_spec,
                &raw_edit_spec,
                preview_start,
                start_s,
                preview_end - preview_start,
                (target_w, target_h),
                true, // draft matte — cepat untuk Preview
                prepared.behind_captions_ass.as_deref(),
                progress.is_some().then_some(&behind_cb as &(dyn Fn(f64) + Send + Sync)),
            )
            .await;
        let behind_layer_ms = behind_started.elapsed().as_millis() as u64;
        let _ = tokio::fs::remove_file(&clean_tmp).await;
        if let Some(p) = &prepared.behind_captions_ass {
            let _ = tokio::fs::remove_file(p).await;
        }
        if let Err(e) = behind_res {
            warn!("Layer belakang subjek dilewati di preview: {}", e);
        }
        // Hook depan (footage / cold open) lalu close footage di akhir.
        let hook_close_started = std::time::Instant::now();
        self.prepend_hook_if_any(
            clip_id,
            &output_tmp,
            &raw_edit_spec,
            Some(source_path.as_path()),
            (target_w, target_h),
            start_s,
        )
        .await;
        self.append_close_footage_if_any(clip_id, &output_tmp, &raw_edit_spec, (target_w, target_h))
            .await;
        let hook_close_ms = hook_close_started.elapsed().as_millis() as u64;

        // Render ke file sementara lalu ganti, agar pemutar yang sedang memutar versi lama tidak rusak
        report(PreviewStage::Finalizing, 0.5);
        validate_rendered_video(&output_tmp).await?;
        replace_file(&output_tmp, &output_path).await?;
        info!("Preview render successfully saved to {:?}", output_path);
        tracing::info!(
            target: "clipforge::perf",
            operation = "motion_preview",
            %clip_id,
            prepare_motion_ms,
            base_render_ms,
            behind_layer_ms,
            hook_close_ms,
            total_render_ms = total_started.elapsed().as_millis() as u64,
            cache_hit = false,
            success = true,
            "[PERF]"
        );
        if let Some(key) = cache_key {
            let _ = tokio::fs::write(&key_path, key).await;
        }
        let base_written = tokio::fs::metadata(&base_tmp).await.map(|m| m.len() > 0).unwrap_or(false);
        if let (Some(key), true) = (base_key, base_written) {
            let _ = tokio::fs::remove_file(&base_key_path).await;
            match replace_file(&base_tmp, &base_path).await {
                Ok(()) => {
                    let _ = tokio::fs::write(&base_key_path, key).await;
                }
                Err(e) => warn!("Video dasar preview tidak bisa diganti: {}", e),
            }
        }

        Ok(output_path)

    }

    /// Preview penuh yang sudah ada dan masih cocok dengan rentang, edit spec, motion plan, dan profil hardware aktif.
    pub async fn cached_preview(&self, clip_id: Uuid, with_captions: bool) -> Option<PathBuf> {
        let row = sqlx::query(
            "SELECT start_s::float8 AS start_s, end_s::float8 AS end_s, edit_spec, motion_spec FROM clips WHERE id = $1",
        )
        .bind(clip_id)
        .fetch_optional(&self.pool)
        .await
        .ok()??;
        let edit_spec: serde_json::Value = row.try_get("edit_spec").unwrap_or_default();
        let motion_spec: serde_json::Value = row
            .try_get::<Option<serde_json::Value>, _>("motion_spec")
            .ok()
            .flatten()
            .unwrap_or_else(|| serde_json::json!({}));
        let hw = clipforge_media::hardware_capabilities().await;
        let effective_profile = clipforge_media::hw_profile::effective_draft_profile(hw);
        let key = format!(
            "{}:{}",
            preview_cache_key(row.get("start_s"), row.get("end_s"), &edit_spec, &motion_spec, with_captions),
            effective_profile.as_str()
        );
        let dir = self.config.work_dir.join("previews");
        let video = dir.join(format!("{}_preview.mp4", clip_id));
        let stored = tokio::fs::read_to_string(dir.join(format!("{}_preview.key", clip_id))).await.ok()?;
        (stored == key && tokio::fs::metadata(&video).await.map(|m| m.len() > 0).unwrap_or(false)).then_some(video)
    }

    /// Video dasar (tanpa teks) dari preview penuh terakhir, bila kamera/efek/media klip belum berubah.
    /// Tetap berlaku walau teks digeser atau gaya caption diganti.
    /// Mengembalikan path dan kuncinya (untuk cache-buster URL).
    pub async fn cached_preview_base(&self, clip_id: Uuid) -> Option<(PathBuf, String)> {
        let row = sqlx::query(
            "SELECT start_s::float8 AS start_s, end_s::float8 AS end_s, edit_spec, motion_spec FROM clips WHERE id = $1",
        )
        .bind(clip_id)
        .fetch_optional(&self.pool)
        .await
        .ok()??;
        let edit_spec: serde_json::Value = row.try_get("edit_spec").unwrap_or_default();
        let motion_spec: serde_json::Value = row
            .try_get::<Option<serde_json::Value>, _>("motion_spec")
            .ok()
            .flatten()
            .unwrap_or_else(|| serde_json::json!({}));
        let hw = clipforge_media::hardware_capabilities().await;
        let effective_profile = clipforge_media::hw_profile::effective_draft_profile(hw);
        let key = format!(
            "{}:{}",
            base_preview_cache_key(row.get("start_s"), row.get("end_s"), &edit_spec, &motion_spec),
            effective_profile.as_str()
        );
        let dir = self.config.work_dir.join("previews");
        let video = dir.join(format!("{}_preview_base.mp4", clip_id));
        let stored = tokio::fs::read_to_string(dir.join(format!("{}_preview_base.key", clip_id))).await.ok()?;
        (stored == key && tokio::fs::metadata(&video).await.map(|m| m.len() > 0).unwrap_or(false))
            .then_some((video, key))
    }



    /// Tahap 3: Render clip final yang telah disetujui beserta pembakaran auto-caption (FR-12, FR-47, FR-48, FR-64)

    pub async fn process_render(&self, clip_id: Uuid) -> Result<PathBuf, CoreError> {
        self.process_render_variant(clip_id, RenderVariant::Motion, None).await
    }

    /// Render final. `Plain` mengabaikan motion plan AI (tetap caption, hook, overlay, efek timeline).
    pub async fn process_render_variant(
        &self,
        clip_id: Uuid,
        variant: RenderVariant,
        progress: Option<&(dyn Fn(PreviewStage, f64) + Send + Sync)>,
    ) -> Result<PathBuf, CoreError> {
        let total_started = std::time::Instant::now();
        let report = |stage: PreviewStage, frac: f64| {
            if let Some(cb) = progress {
                cb(stage, frac);
            }
        };
        info!("Starting {} render for clip {}", variant.as_str(), clip_id);



        let row = sqlx::query(

            r#"

            SELECT c.start_s::float8 as start_s, c.end_s::float8 as end_s, c.edit_spec, c.motion_spec, s.path as source_path

            FROM clips c

            JOIN sources s ON s.id = c.source_id

            WHERE c.id = $1

            "#,

        )

        .bind(clip_id)

        .fetch_one(&self.pool)

        .await

        .map_err(|e| {

            CoreError::ExternalService(format!("Failed to fetch clip for render: {}", e))

        })?;



        let start_s: f64 = row.get("start_s");

        let end_s: f64 = row.get("end_s");

        let raw_edit_spec: serde_json::Value = row.get("edit_spec");
        let motion_spec: serde_json::Value = match variant {
            RenderVariant::Motion => row
                .try_get::<Option<serde_json::Value>, _>("motion_spec")
                .ok()
                .flatten()
                .unwrap_or_else(|| serde_json::json!({})),
            RenderVariant::Plain => serde_json::json!({}),
        };

        let source_path_str: String = row.get("source_path");

        let source_path = PathBuf::from(&source_path_str);

        let renders_dir = self.config.work_dir.join("renders");

        tokio::fs::create_dir_all(&renders_dir).await?;

        let output_clip_path = renders_dir.join(variant.file_name(clip_id));
        let output_tmp = renders_dir.join(format!("{}_{}.tmp.mp4", clip_id, variant.as_str()));
        let cancel = export_cancel_state(clip_id);
        let cancel_epoch = cancel.epoch.load(std::sync::atomic::Ordering::SeqCst);
        let _ = tokio::fs::remove_file(&output_tmp).await;
        ensure_export_not_cancelled(&cancel, cancel_epoch, clip_id)?;
        clipforge_media::ensure_sufficient_disk_space(&self.config.work_dir, 512)
            .map_err(CoreError::Validation)?;
        let source_has_audio = FfmpegMedia::probe_has_audio(&source_path).await;

        let (_, _, edit_spec) = self.get_clip_captions(clip_id).await?;

        let show_captions = raw_edit_spec

            .get("show_captions")

            .and_then(|v| v.as_bool())

            .unwrap_or(true);

        let is_caption_disabled = !show_captions || edit_spec.preset.as_deref() == Some("none");

        let crop_mode = resolve_crop_mode(&raw_edit_spec, &motion_spec);
        let background_mode: &str =
            resolve_export_background_mode(&raw_edit_spec, &motion_spec, &crop_mode);



        let (target_w, target_h) = export_target_dims(&raw_edit_spec);
        info!(
            "Export canvas {}x{} (resolution={})",
            target_w,
            target_h,
            raw_edit_spec
                .get("resolution")
                .and_then(|v| v.as_str())
                .unwrap_or("1080p")
        );

        let ass_path = renders_dir.join(format!("{}_{}.ass", clip_id, variant.as_str()));
        if matches!(variant, RenderVariant::Motion)
            && clipforge_core::feature_flags().gaming_motion_engine
            && is_gaming_composition_active(&raw_edit_spec)
        {
            if let Some(gc_val) = raw_edit_spec.get("gaming_composition") {
                if let Ok(plan) =
                    clipforge_media::gaming_composition::GamingCompositionPlan::parse_and_migrate(
                        gc_val,
                    )
                {
                    if !plan.segments.is_empty() && plan.validate().is_ok() {
                        info!(
                            %clip_id,
                            renderer_selected = "gaming_composition_render",
                            "Exporting clip using Gaming Motion Engine"
                        );
                        report(PreviewStage::Render, 0.2);
                        self.render_gme_with_overlays(
                            clip_id,
                            &source_path,
                            &output_tmp,
                            &ass_path,
                            &plan,
                            clipforge_media::gaming_composition_render::CompositionRenderQuality::ExportFull,
                            start_s,
                            end_s,
                            start_s,
                            end_s,
                            background_mode,
                            &motion_spec,
                            &raw_edit_spec,
                            !is_caption_disabled,
                            false,
                        )
                        .await?;
                        if let Err(e) = ensure_export_not_cancelled(&cancel, cancel_epoch, clip_id) {
                            let _ = tokio::fs::remove_file(&output_tmp).await;
                            return Err(e);
                        }
                        report(PreviewStage::Finalizing, 0.5);
                        if let Err(e) = validate_rendered_video_with_audio(&output_tmp, source_has_audio).await {
                            let _ = tokio::fs::remove_file(&output_tmp).await;
                            return Err(e);
                        }
                        replace_file(&output_tmp, &output_clip_path).await?;
                        sqlx::query(
                            r#"UPDATE clips SET render_path = $1, state = 'rendered' WHERE id = $2"#,
                        )
                        .bind(output_clip_path.to_string_lossy().to_string())
                        .bind(clip_id)
                        .execute(&self.pool)
                        .await
                        .map_err(|e| CoreError::ExternalService(format!("Failed to update clip render state: {}", e)))?;
                        return Ok(output_clip_path);
                    }
                }
            }
        }
        report(PreviewStage::Prepare, 0.0);
        let prepare_started = std::time::Instant::now();
        let prepared = self
            .prepare_motion_render(
                clip_id,
                &source_path,
                start_s,
                end_s,
                background_mode,
                &motion_spec,
                &raw_edit_spec,
                !is_caption_disabled,
                target_w,
                target_h,
                &ass_path,
            )
            .await?;
        let prepare_motion_ms = prepare_started.elapsed().as_millis() as u64;
        if let Err(e) = ensure_export_not_cancelled(&cancel, cancel_epoch, clip_id) {
            let _ = tokio::fs::remove_file(&output_tmp).await;
            return Err(e);
        }

        report(PreviewStage::Render, 0.0);
        let render_started = std::time::Instant::now();
        let render_cb = |f: f64| report(PreviewStage::Render, f);
        let mut opts = prepared.options_with_edit(0.0, &raw_edit_spec);
        if progress.is_some() {
            opts.progress = Some(&render_cb);
        }
        let clean_path = output_tmp.with_extension("clean.mp4");
        if edit_has_behind_media(&raw_edit_spec) {
            opts.clean_output = Some(&clean_path);
        }
        {
            let render_fut = FfmpegMedia::render_clip_with_motion(
                &source_path,
                &output_tmp,
                start_s,
                end_s,
                background_mode,
                target_w,
                target_h,
                true,
                prepared.ass_written.then_some(ass_path.as_path()),
                Some(&prepared.fixed_spec),
                opts,
            );
            tokio::pin!(render_fut);
            loop {
                tokio::select! {
                    res = &mut render_fut => {
                        if let Err(e) = res {
                            let _ = tokio::fs::remove_file(&output_tmp).await;
                            let _ = tokio::fs::remove_file(&clean_path).await;
                            return Err(e);
                        }
                        break;
                    }
                    _ = cancel.notify.notified() => {
                        if let Err(e) = ensure_export_not_cancelled(&cancel, cancel_epoch, clip_id) {
                            let _ = tokio::fs::remove_file(&output_tmp).await;
                            let _ = tokio::fs::remove_file(&clean_path).await;
                            return Err(e);
                        }
                    }
                }
            }
        }
        let base_render_ms = render_started.elapsed().as_millis() as u64;
        if let Err(e) = ensure_export_not_cancelled(&cancel, cancel_epoch, clip_id) {
            let _ = tokio::fs::remove_file(&output_tmp).await;
            let _ = tokio::fs::remove_file(&clean_path).await;
            return Err(e);
        }
        report(PreviewStage::Behind, 0.0);
        let behind_started = std::time::Instant::now();
        let behind_cb = |f: f64| report(PreviewStage::Behind, f);
        let behind_res = self
            .apply_behind_layers(
                &output_tmp,
                Some(&clean_path),
                &prepared.fixed_spec,
                &raw_edit_spec,
                start_s,
                start_s,
                end_s - start_s,
                (target_w, target_h),
                false, // export: matte kualitas penuh
                prepared.behind_captions_ass.as_deref(),
                progress.is_some().then_some(&behind_cb as &(dyn Fn(f64) + Send + Sync)),
            )
            .await;
        let behind_layer_ms = behind_started.elapsed().as_millis() as u64;
        let _ = tokio::fs::remove_file(&clean_path).await;
        if let Some(p) = &prepared.behind_captions_ass {
            let _ = tokio::fs::remove_file(p).await;
        }
        if let Err(e) = behind_res {
            warn!("Layer belakang subjek dilewati di export: {}", e);
        }
        if let Err(e) = ensure_export_not_cancelled(&cancel, cancel_epoch, clip_id) {
            let _ = tokio::fs::remove_file(&output_tmp).await;
            return Err(e);
        }

        // Bagian tengah yang dihapus di track video editor ikut dibuang dari hasil export
        let hook_close_started = std::time::Instant::now();
        if let Some(keep) = clipforge_media::transform::timeline_keep_ranges(&raw_edit_spec, start_s, end_s) {
            if let Err(e) = FfmpegMedia::cut_to_ranges(&output_tmp, &keep, true).await {
                let _ = tokio::fs::remove_file(&output_tmp).await;
                return Err(e);
            }
        }
        // Hook depan dulu, lalu outro setelah jump-cut.
        self.prepend_hook_if_any(
            clip_id,
            &output_tmp,
            &raw_edit_spec,
            Some(source_path.as_path()),
            (target_w, target_h),
            start_s,
        )
        .await;
        self.append_close_footage_if_any(
            clip_id,
            &output_tmp,
            &raw_edit_spec,
            (target_w, target_h),
        )
        .await;
        let hook_close_ms = hook_close_started.elapsed().as_millis() as u64;

        if let Err(e) = ensure_export_not_cancelled(&cancel, cancel_epoch, clip_id) {
            let _ = tokio::fs::remove_file(&output_tmp).await;
            return Err(e);
        }
        report(PreviewStage::Finalizing, 0.5);
        // Validasi sebelum publikasi atomik agar output korup tidak menimpa hasil lama yang valid.
        if let Err(e) = validate_rendered_video_with_audio(&output_tmp, source_has_audio).await {
            let _ = tokio::fs::remove_file(&output_tmp).await;
            return Err(e);
        }
        replace_file(&output_tmp, &output_clip_path).await?;



        sqlx::query(

            r#"

            UPDATE clips

            SET render_path = $1, state = 'rendered'

            WHERE id = $2

            "#,

        )

        .bind(output_clip_path.to_string_lossy().to_string())

        .bind(clip_id)

        .execute(&self.pool)

        .await

        .map_err(|e| {

            CoreError::ExternalService(format!("Failed to update clip render_path: {}", e))

        })?;



        info!("Render successfully finished for clip {}", clip_id);
        tracing::info!(
            target: "clipforge::perf",
            operation = "final_export",
            %clip_id,
            variant = variant.as_str(),
            prepare_motion_ms,
            base_render_ms,
            behind_layer_ms,
            hook_close_ms,
            total_render_ms = total_started.elapsed().as_millis() as u64,
            success = true,
            "[PERF]"
        );

        Ok(output_clip_path)

    }

}
