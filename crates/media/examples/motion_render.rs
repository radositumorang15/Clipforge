//! Render uji motion tanpa DB:
//! cargo run -p clipforge-media --example motion_render -- <video> <start_s> <end_s> <plan.json> <out.mp4> [crop_mode] [face.json] [kata kata transkrip...]
use clipforge_media::caption::{generate_ass_full, get_builtin_preset, group_caption_pages, parse_user_overlays, TranscriptWord};
use clipforge_media::motion_scene::{build_motion_scene, resolve_motion_spec, words_from_pages};
use clipforge_media::{text_layout, FaceTrack, FfmpegMedia, MotionRenderOptions};
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 6 {
        eprintln!("usage: motion_render <video> <start_s> <end_s> <plan.json> <out.mp4> [crop_mode] [face.json|-] [words...]");
        std::process::exit(2);
    }
    let input = PathBuf::from(&args[1]);
    let start_s: f64 = args[2].parse().unwrap();
    let end_s: f64 = args[3].parse().unwrap();
    let spec: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[4]).unwrap()).unwrap();
    let output = PathBuf::from(&args[5]);
    let crop_mode = args.get(6).map(String::as_str).unwrap_or("center");
    let face: Option<FaceTrack> = args
        .get(7)
        .filter(|p| p.as_str() != "-")
        .map(|p| serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap());
    let text: Vec<&str> = args.iter().skip(8).map(String::as_str).collect();

    let dur = end_s - start_s;
    let step = dur / text.len().max(1) as f64;
    // MOTION_WORDS=words.json: [{word,start_s,end_s}] dengan waktu absolut sumber (dari /clips/{id}/transcript)
    let transcript: Vec<TranscriptWord> = match std::env::var("MOTION_WORDS") {
        Ok(path) => {
            let raw = std::fs::read_to_string(path).unwrap();
            let list: Vec<serde_json::Value> = serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap();
            list.iter()
                .enumerate()
                .map(|(i, v)| TranscriptWord {
                    idx: i as i32,
                    start_s: v["start_s"].as_f64().unwrap_or(0.0) - start_s,
                    end_s: v["end_s"].as_f64().unwrap_or(0.0) - start_s,
                    word: v["word"].as_str().unwrap_or("").to_string(),
                    interpolated: false,
                })
                .collect()
        }
        Err(_) => text
            .iter()
            .enumerate()
            .map(|(i, w)| TranscriptWord {
                idx: i as i32,
                start_s: i as f64 * step,
                end_s: i as f64 * step + step * 0.85,
                word: w.to_string(),
                interpolated: false,
            })
            .collect(),
    };
    let (w, h) = (1080u32, 1920u32);
    let preset = get_builtin_preset("bold_bounce");
    let pages = group_caption_pages(&transcript, 0.0, dur, &preset, None);
    let words = words_from_pages(&pages);
    let plan = resolve_motion_spec(&spec, &words);
    let mut scene = plan.as_ref().map(|p| build_motion_scene(p, w, h, &words));
    let overlays = parse_user_overlays(&spec);
    let src = FfmpegMedia::probe_dimensions(&input).await.ok();
    let layout = text_layout::TextLayout::from_edit_spec(&spec).with_face(face.as_ref(), src, Some(&spec));
    if let Some(s) = scene.as_mut() {
        layout.apply_scene(s);
    }
    println!("face floor {:?}, split {:?}", layout.face_floor, layout.split);
    let ass = generate_ass_full(&pages, &preset, None, w, h, None, Some(&spec), scene.as_ref(), &overlays, &layout);
    let ass_path = output.with_extension("ass");
    std::fs::write(&ass_path, ass).unwrap();
    if let Some(s) = &scene {
        println!("scene: {} texts, {} shapes, {} images, {} flashes, {} sfx", s.texts.len(), s.shapes.len(), s.images.len(), s.flashes.len(), s.sfx.len());
    }

    // MOTION_OFFSET=detik: render hanya sebagian klip (seperti preview range) dengan waktu plan tetap sinkron
    let offset: f64 = std::env::var("MOTION_OFFSET").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    // MOTION_FX="Noir:0:3,Vibrant:4:6" = efek timeline (preset:mulai:selesai detik relatif klip)
    let mut effects = clipforge_media::TimedEffect::from_style_grade(&spec, dur);
    effects.extend(std::env::var("MOTION_FX").unwrap_or_default().split(',').filter_map(|e| {
        let p: Vec<&str> = e.split(':').collect();
        Some(clipforge_media::TimedEffect {
            preset: p.first()?.to_string(),
            intensity: 0.9,
            start_s: p.get(1)?.parse().ok()?,
            end_s: p.get(2)?.parse().ok()?,
        })
    }));
    let t = std::time::Instant::now();
    FfmpegMedia::render_clip_with_motion(
        &input,
        &output,
        start_s + offset,
        end_s,
        crop_mode,
        w,
        h,
        false,
        Some(&ass_path),
        Some(&spec),
        MotionRenderOptions {
            resolved: plan.as_ref(),
            scene: scene.as_ref(),
            face_track: face.as_ref(),
            time_offset_s: offset,
            progress: Some(&|f| println!("progress {:.0}%", f * 100.0)),
            effects: &effects,
            media: &[],
            timeline_sfx: &[],
            base_output: None,
            clean_output: None,
            angles: &[],
            draft: false,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    println!("rendered {:?} in {:.1}s", output, t.elapsed().as_secs_f64());
}
