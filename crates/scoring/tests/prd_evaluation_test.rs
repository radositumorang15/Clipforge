use clipforge_core::{Brief, ClipSignals, Niche};
use clipforge_scoring::{
    CandidateWindow, SignalWeights, compute_composite_score_with_weights, compute_percentile_ranks,
    select_final_clips,
};

/// PRD Bagian 10: Uji Validasi Brief & HTTP 422 (OPT-04)
/// Lulus bila:
/// 1. Alias lama terbaca benar.
/// 2. Nilai di luar batas (clip_count di luar 1..50, teks melebihi batas) ditolak dengan Validation error.
#[test]
fn test_prd_brief_validation_and_alias_mapping() {
    // 1. Alias lama terbaca dengan benar
    let old_options = serde_json::json!({
        "target_clip_count": 7,
        "target_duration": "15-30s",
        "niche": "Epic & Clutch Plays",
        "video_goal": "Viral / FYP",
        "target_audience": "Gamer TikTok",
        "custom_prompt": "Fokus pada momen clutch ronde terakhir"
    });

    let brief = Brief::from_options(&old_options).expect("Brief harus berhasil membaca alias lama");
    assert_eq!(brief.clip_count, 7);
    assert_eq!(brief.duration_preset.as_str(), "15-30s");
    assert_eq!(brief.niche, Niche::EpicClutch);

    // 2. Batas clip_count (1..50)
    let invalid_count = serde_json::json!({ "clip_count": 99 });
    assert!(Brief::from_options(&invalid_count).is_err(), "clip_count > 50 harus ditolak");

    let zero_count = serde_json::json!({ "clip_count": 0 });
    assert!(Brief::from_options(&zero_count).is_err(), "clip_count = 0 harus ditolak");

    // 3. Batas target_audience (maksimal 200 karakter)
    let long_aud = "A".repeat(201);
    let invalid_aud = serde_json::json!({ "target_audience": long_aud });
    assert!(Brief::from_options(&invalid_aud).is_err(), "target_audience > 200 harus ditolak");

    // 4. Batas custom_prompt (maksimal 500 karakter)
    let long_prompt = "P".repeat(501);
    let invalid_prompt = serde_json::json!({ "custom_prompt": long_prompt });
    assert!(Brief::from_options(&invalid_prompt).is_err(), "custom_prompt > 500 harus ditolak");
}

/// PRD Bagian 10: Uji Normalisasi Peringkat Persentil (Percentile Rank) (PRD Bagian 6 Langkah 3)
#[test]
fn test_prd_percentile_rank_scaling() {
    // Nilai kepadatan bicara mentah (misal kata per detik: 0.5 s.d 3.5)
    let raw_values = vec![0.5f32, 1.2, 2.0, 3.5, 1.8];
    let ranks = compute_percentile_ranks(&raw_values);

    assert_eq!(ranks.len(), 5);
    // Nilai terkecil (0.5) harus mendapat persentil 0.0
    assert_eq!(ranks[0], 0.0);
    // Nilai terbesar (3.5) harus mendapat persentil 1.0
    assert_eq!(ranks[3], 1.0);
    // Nilai di antara terurut secara proporsional
    assert!(ranks[1] < ranks[4]);
    assert!(ranks[4] < ranks[2]);
}

/// PRD Bagian 10: Uji Sebaran Klip pada Fixture Video 3 Jam (10800 Detik) (OPT-01, D1)
#[test]
fn test_prd_clip_distribution_across_3_hour_video() {
    let duration_s = 10800.0f64;
    let mut candidates = Vec::new();
    let weights = SignalWeights::for_niche(Niche::General);

    let mut t = 0.0f64;
    while t + 40.0 <= duration_s {
        let is_peak_1 = (t - 1200.0).abs() < 120.0;
        let is_peak_2 = (t - 4200.0).abs() < 120.0;
        let is_peak_3 = (t - 9000.0).abs() < 120.0;

        let hook_score = if is_peak_1 || is_peak_2 || is_peak_3 { 0.92f32 } else { 0.55f32 };
        let energy = if is_peak_1 || is_peak_2 || is_peak_3 { 0.88f32 } else { 0.40f32 };
        let spike = if is_peak_1 || is_peak_2 || is_peak_3 { 0.85f32 } else { 0.10f32 };

        let signals = ClipSignals {
            audio_energy: Some(energy),
            speech_density: Some(0.70),
            energy_spike: Some(spike),
            scene_motion: None,
            audio_event: None,
            visual_epic: None,
            text_hook: Some(hook_score),
        };

        let score = compute_composite_score_with_weights(&signals, &weights);

        let text = if is_peak_1 {
            format!("pembukaan diskusi strategi bisnis finansial permodalan modal awal detik {:.0}", t)
        } else if is_peak_2 {
            format!("teknik analisa teknikal saham trading crypto manajemen risiko detik {:.0}", t)
        } else if is_peak_3 {
            format!("kesimpulan nasihat masa depan pensiun perencanaan dividen detik {:.0}", t)
        } else if t < 3000.0 {
            format!("review perangkat keras gadget komputer laptop rakitan performa tinggi detik {:.0}", t)
        } else if t < 6000.0 {
            format!("wawancara bintang tamu kisah inspiratif perjuangan karir profesional detik {:.0}", t)
        } else {
            format!("tips produktivitas kerja remote manajemen waktu dan kesehatan mental detik {:.0}", t)
        };

        candidates.push(CandidateWindow {
            start_s: t,
            end_s: t + 40.0,
            signals,
            score,
            reason: format!("Momen pada {:.0}s", t),
            text,
        });

        t += 30.0;
    }

    let selected = select_final_clips(candidates, 5, 60.0, 0.40);
    assert_eq!(selected.len(), 5, "Harus memilih 5 klip terbaik");

    // 1. Tidak semua klip di 10% durasi pertama (< 1080 detik)
    let first_10_percent = selected.iter().filter(|c| c.start_s < 1080.0).count();
    assert!(
        first_10_percent < selected.len(),
        "Klip tidak boleh semuanya berada di 10% durasi pertama (D1 regression)"
    );

    // 2. Klip mencakup minimal dua dari tiga area puncak (1200s, 4200s, 9000s)
    let has_peak_1 = selected.iter().any(|c| (c.start_s - 1200.0).abs() < 150.0);
    let has_peak_2 = selected.iter().any(|c| (c.start_s - 4200.0).abs() < 150.0);
    let has_peak_3 = selected.iter().any(|c| (c.start_s - 9000.0).abs() < 150.0);

    let peak_count = [has_peak_1, has_peak_2, has_peak_3].iter().filter(|&&p| p).count();
    assert!(
        peak_count >= 2,
        "Klip terpilih harus mencakup minimal 2 dari 3 puncak utama di seluruh video (ditemukan: {})",
        peak_count
    );
}

/// PRD Bagian 10: Uji Jarak Minimum 60 Detik (OPT-08)
#[test]
fn test_prd_minimum_gap_enforcement() {
    let min_gap_s = 60.0f64;

    let candidates = vec![
        CandidateWindow {
            start_s: 100.0,
            end_s: 140.0,
            signals: ClipSignals::default(),
            score: 0.95,
            reason: "paling tinggi".into(),
            text: "ucapan pertama tentang strategi bisnis".into(),
        },
        CandidateWindow {
            start_s: 130.0,
            end_s: 170.0,
            signals: ClipSignals::default(),
            score: 0.92,
            reason: "terlalu dekat".into(),
            text: "ucapan kedua bertumpuk di waktu yang sama".into(),
        },
        CandidateWindow {
            start_s: 170.0,
            end_s: 210.0,
            signals: ClipSignals::default(),
            score: 0.90,
            reason: "kurang dari 60s".into(),
            text: "ucapan ketiga terlalu dekat dengan pertama".into(),
        },
        CandidateWindow {
            start_s: 250.0,
            end_s: 290.0,
            signals: ClipSignals::default(),
            score: 0.85,
            reason: "jarak aman".into(),
            text: "analisa teknikal grafik saham hari ini".into(),
        },
    ];

    let selected = select_final_clips(candidates, 3, min_gap_s, 0.40);
    assert_eq!(selected.len(), 2);

    for i in 0..selected.len() {
        for j in (i + 1)..selected.len() {
            let gap = if selected[j].start_s >= selected[i].end_s {
                selected[j].start_s - selected[i].end_s
            } else {
                selected[i].start_s - selected[j].end_s
            };
            assert!(
                gap >= min_gap_s,
                "Jarak antar klip ({:.1}s) harus >= {:.1}s",
                gap,
                min_gap_s
            );
        }
    }
}

/// PRD Bagian 10: Uji Tanpa Konstanta & Renormalisasi Sinyal (OPT-02, OPT-18)
#[test]
fn test_prd_no_fake_constants_and_renormalization() {
    let weights = SignalWeights::for_niche(Niche::PodcastTalk);

    let signals_a = ClipSignals {
        speech_density: Some(0.80),
        text_hook: Some(0.90),
        audio_energy: None,
        scene_motion: None,
        audio_event: None,
        visual_epic: None,
        energy_spike: None,
    };

    let signals_b = ClipSignals {
        speech_density: Some(0.40),
        text_hook: Some(0.60),
        audio_energy: None,
        scene_motion: None,
        audio_event: None,
        visual_epic: None,
        energy_spike: None,
    };

    let score_a = compute_composite_score_with_weights(&signals_a, &weights);
    let score_b = compute_composite_score_with_weights(&signals_b, &weights);

    assert!(
        (score_a - score_b).abs() > 0.1,
        "Skor harus berbeda sesuai sinyal riil, tidak boleh identik konstan"
    );

    // Renormalisasi tidak menekan skor ke 0 saat sinyal lain None:
    let expected_a = (weights.speech_density * 0.80 + weights.text_hook * 0.90)
        / (weights.speech_density + weights.text_hook);
    assert!((score_a - expected_a).abs() < 1e-4);
}

/// PRD Bagian 10: Uji Deduplikasi Teks Jaccard (OPT-08, FR-30)
#[test]
fn test_prd_jaccard_text_deduplication() {
    let w1 = CandidateWindow {
        start_s: 100.0,
        end_s: 140.0,
        signals: ClipSignals::default(),
        score: 0.95,
        reason: "asli".into(),
        text: "investasi saham untuk pemula belajar analisa teknikal dividen".into(),
    };
    let w2 = CandidateWindow {
        start_s: 300.0,
        end_s: 340.0,
        signals: ClipSignals::default(),
        score: 0.90,
        reason: "teks duplikat".into(),
        text: "investasi saham untuk pemula belajar analisa teknikal dividen harian".into(),
    };
    let w3 = CandidateWindow {
        start_s: 500.0,
        end_s: 540.0,
        signals: ClipSignals::default(),
        score: 0.85,
        reason: "unik".into(),
        text: "manajemen psikologi trading dan pengendalian emosi saat pasar crash".into(),
    };

    let selected = select_final_clips(vec![w1, w2, w3], 3, 60.0, 0.40);
    assert_eq!(
        selected.len(),
        2,
        "Klip dengan teks hampir duplikat harus disaring oleh dedup Jaccard"
    );
    assert_eq!(selected[0].reason, "asli");
    assert_eq!(selected[1].reason, "unik");
}
