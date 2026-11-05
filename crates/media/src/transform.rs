use clipforge_motion::resolve::{ResolvedBeat, ResolvedMotionPlan};
use clipforge_motion::spec::{CompositionFamily, Ease};
use std::path::Path;

/// Menghasilkan ekspresi FFmpeg per-frame untuk easing fungsi f(t) in [0, 1]
pub fn build_easing_expr(ease: Ease, t_start: f64, dur_s: f64) -> String {
    let d = dur_s.max(0.05);
    let u = format!("clip((t-{:.3})/{:.3}\\,0\\,1)", t_start, d);

    match ease {
        Ease::Linear => u,
        Ease::OutCubic => format!("(1-pow(1-{},3))", u),
        Ease::InCubic => format!("pow({},3)", u),
        Ease::InOutSine => format!("(0.5*(1-cos(3.14159265*{})))", u),
        Ease::OutBack => {
            format!("(1+2.70158*pow({}-1,3)+1.70158*pow({}-1,2))", u, u)
        }
        Ease::OutExpo => {
            format!("if(gte({}\\,1)\\,1\\,1-pow(2\\,-10*{}))", u, u)
        }
        Ease::Spring => {
            format!("(1-cos({}*12.56637)*exp(-{}*4))", u, u)
        }
    }
}

/// Menghasilkan ekspresi FFmpeg scale factor S(t) untuk beat tertentu
pub fn build_beat_scale_expr(beat: &ResolvedBeat) -> String {
    let t_start = beat.start_ms as f64 / 1000.0;
    let dur_s = (beat.video_transform.dur_ms as f64 / 1000.0).max(0.1);
    let s_from = beat.video_transform.scale_from;
    let s_to = beat.video_transform.scale_to;

    let ease_expr = build_easing_expr(beat.video_transform.ease, t_start, dur_s);
    format!("({:.3}+({:.3}-{:.3})*{})", s_from, s_to, s_from, ease_expr)
}

/// Menghasilkan ekspresi tilt/rotasi sudut dalam radian untuk beat tertentu
pub fn build_beat_rotation_expr(beat: &ResolvedBeat) -> Option<String> {
    if beat.video_transform.tilt_deg.abs() < 0.1 {
        return None;
    }
    let t_start = beat.start_ms as f64 / 1000.0;
    let dur_s = (beat.video_transform.dur_ms as f64 / 1000.0).max(0.1);
    let rad = (beat.video_transform.tilt_deg as f64) * std::f64::consts::PI / 180.0;
    let ease_expr = build_easing_expr(beat.video_transform.ease, t_start, dur_s);

    Some(format!("({:.4}*{})", rad, ease_expr))
}

/// Menghasilkan rantai filter video kompleks lengkap FFmpeg untuk seluruh ResolvedMotionPlan
pub fn build_ffmpeg_motion_filter(
    plan: &ResolvedMotionPlan,
    target_w: u32,
    target_h: u32,
    _duration_s: f64,
    ass_suffix: &str,
) -> String {
    let w = target_w;
    let h = target_h;

    // Evaluasi ekspresi dinamis zoom scale S(t) untuk full 9:16 portrait video
    // S(t) = if(between(t, s1, e1), S1(t), if(between(t, s2, e2), S2(t), ... 1.0))
    let mut full_scale_pieces = Vec::new();
    let mut blur_pieces = Vec::new();

    for beat in &plan.beats {
        let s = beat.start_ms as f64 / 1000.0;
        let e = beat.end_ms as f64 / 1000.0;
        if e <= s {
            continue;
        }

        let scale_expr = build_beat_scale_expr(beat);
        full_scale_pieces.push(format!("if(between(t\\,{:.2}\\,{:.2})\\,{}\\", s, e, scale_expr));

        if beat.family == CompositionFamily::QuoteSerifOverBlur {
            blur_pieces.push(format!("between(t\\,{:.2}\\,{:.2})", s, e));
        }
    }

    // Bangun nested IF untuk scale S(t)
    let mut full_scale_expr = "1.0".to_string();
    for piece in full_scale_pieces.into_iter().rev() {
        full_scale_expr = format!("{},{})", piece, full_scale_expr);
    }

    let blur_filter = if !blur_pieces.is_empty() {
        format!(",boxblur=18:enable='{}'", blur_pieces.join("+"))
    } else {
        "".to_string()
    };

    // Seluruh beat dirender full-bleed 9:16 dengan kamera dinamis & ekspresi easing per frame (PRD v4 §5 & v4.1 §2)
    format!(
        "[0:v]crop=w='min(iw\\,ih*{w}/{h})/{scale}':h='min(ih\\,iw*{h}/{w})/{scale}',\
         scale={w}:{h}{blur}{ass_suffix}[vout]",
        w = w,
        h = h,
        scale = full_scale_expr,
        blur = blur_filter,
        ass_suffix = ass_suffix
    )
}

/// Membangun rantai audio filter untuk sinkronisasi SFX
pub fn build_ffmpeg_sfx_filter(plan: &ResolvedMotionPlan) -> Option<String> {
    let mut sfx_chains = Vec::new();
    let mut inputs_count = 1usize; // [0:a] adalah ucapan utama

    for beat in &plan.beats {
        for sfx in &beat.sfx {
            let at_ms = beat.start_ms + sfx.at_ms;
            let sfx_idx = inputs_count;
            inputs_count += 1;

            // Periksa apakah file audio wav nyata tersedia di assets
            let file_candidate = sfx.file_path.as_ref().and_then(|p| {
                let norm = p.replace('\\', "/");
                if Path::new(&norm).exists() {
                    Some(norm)
                } else if Path::new(&format!("../{}", norm)).exists() {
                    Some(format!("../{}", norm))
                } else if Path::new(&format!("../../{}", norm)).exists() {
                    Some(format!("../../{}", norm))
                } else {
                    None
                }
            });

            if let Some(real_file) = file_candidate {
                sfx_chains.push(format!(
                    "amovie='{}':loop=0,volume={:.2},adelay={}|{}[sfx{}]",
                    real_file, sfx.vol, at_ms, at_ms, sfx_idx
                ));
            } else {
                let sfx_upper = sfx.id.to_uppercase();
                let synth = match sfx_upper.as_str() {
                    s if s.contains("WHOOSH") || s.contains("RISER") || s.contains("TRANSITION") => {
                        "anoisesrc=d=0.3:c=pink:r=44100,afade=t=in:ss=0:d=0.08,afade=t=out:st=0.15:d=0.15,bandpass=f=800:w=600,volume=0.3"
                    }
                    s if s.contains("POP") || s.contains("BUBBLE") => {
                        "sine=f=580:d=0.12:r=44100,afade=t=out:st=0.03:d=0.09,volume=0.3"
                    }
                    s if s.contains("CLICK") || s.contains("TICK") || s.contains("KEYBOARD") => {
                        "sine=f=1200:d=0.05:r=44100,afade=t=out:st=0.01:d=0.04,volume=0.35"
                    }
                    s if s.contains("IMPACT") || s.contains("DROP") || s.contains("SLAM") || s.contains("BOOM") => {
                        "sine=f=85:d=0.4:r=44100,afade=t=out:st=0.05:d=0.35,volume=0.45"
                    }
                    s if s.contains("CASH") || s.contains("CHIME") || s.contains("DING") => {
                        "sine=f=1850:d=0.3:r=44100,afade=t=out:st=0.05:d=0.25,volume=0.35"
                    }
                    s if s.contains("SCRATCH") || s.contains("BUZZER") || s.contains("WRONG") => {
                        "anoisesrc=d=0.25:c=brown:r=44100,bandpass=f=1300:w=800,volume=0.35"
                    }
                    _ => "anoisesrc=d=0.2:c=pink:r=44100,volume=0.25",
                };

                sfx_chains.push(format!(
                    "{},adelay={}|{}[sfx{}]",
                    synth, at_ms, at_ms, sfx_idx
                ));
            }
        }
    }

    if sfx_chains.is_empty() {
        return None;
    }

    let mut mix_inputs = "[0:a]".to_string();
    for i in 1..inputs_count {
        mix_inputs.push_str(&format!("[sfx{}]", i));
    }

    Some(format!(
        "{};{}amix=inputs={}:duration=first[aout]",
        sfx_chains.join(";"),
        mix_inputs,
        inputs_count
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipforge_motion::resolve::{ResolvedBackground, ResolvedSfx};
    use clipforge_motion::spec::{CompositionFamily, FrameShape, VideoTransform};

    #[test]
    fn test_easing_expressions() {
        let linear = build_easing_expr(Ease::Linear, 0.0, 1.0);
        assert!(linear.contains("clip("));

        let out_cubic = build_easing_expr(Ease::OutCubic, 1.5, 0.5);
        assert!(out_cubic.contains("pow(1-"));

        let in_out_sine = build_easing_expr(Ease::InOutSine, 2.0, 1.2);
        assert!(in_out_sine.contains("cos(3.14159265*"));
    }

    #[test]
    fn test_motion_filter_generation() {
        let beat = ResolvedBeat {
            beat_id: "beat_001".to_string(),
            start_ms: 0,
            end_ms: 3000,
            duration_ms: 3000,
            family: CompositionFamily::PortraitBrollDuotone,
            axes: Default::default(),
            video_transform: VideoTransform {
                frame: FrameShape::Full,
                scale_from: 1.0,
                scale_to: 1.25,
                dur_ms: 400,
                ease: Ease::OutCubic,
                tilt_deg: 0.0,
                shake: None,
                desaturate: 0.0,
                dim_surround: 0.0,
            },
            background: ResolvedBackground {
                kind: "vignette_radial".to_string(),
                center_color: "0xEFEFEF".to_string(),
                edge_color: "0xBDBDBD".to_string(),
                grain: 0.04,
            },
            layers: vec![],
            sfx: vec![ResolvedSfx {
                id: "SFX_WHOOSH_SOFT".to_string(),
                at_ms: 100,
                vol: 0.85,
                file_path: None,
            }],
            enter_transition: None,
            exit_transition: None,
            camera_keyframes: vec![],
            micro_items: vec![],
            annotations: vec![],
            why: None,
            seed: 42,
        };

        let plan = ResolvedMotionPlan {
            schema_version: "motion_plan/3".to_string(),
            style_pack_id: "editorial_light".to_string(),
            total_duration_ms: 3000,
            beats: vec![beat],
        };

        let vf = build_ffmpeg_motion_filter(&plan, 1080, 1920, 3.0, "");
        assert!(vf.contains("crop="));
        assert!(vf.contains("[vout]"));

        let sfx = build_ffmpeg_sfx_filter(&plan);
        assert!(sfx.is_some());
        let sfx_str = sfx.unwrap();
        assert!(sfx_str.contains("adelay=100|100"));
        assert!(sfx_str.contains("amix=inputs=2"));
    }
}
