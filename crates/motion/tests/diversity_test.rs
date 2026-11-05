use clipforge_motion::director::sampler::ConstraintSampler;
use clipforge_motion::director::CreativeDirector;
use clipforge_motion::director::RuleBasedDirector;
use clipforge_motion::spec::CompositionFamily;
use std::collections::HashMap;

#[test]
fn test_sampler_no_adjacent_family_repetition() {
    let mut sampler = ConstraintSampler::default().with_seed(9999);
    let cards = sampler.sample_clip_plan(12);

    assert_eq!(cards.len(), 12);
    for i in 1..cards.len() {
        assert_ne!(
            cards[i].family,
            cards[i - 1].family,
            "Beat {} and Beat {} should not have identical family",
            i - 1,
            i
        );
    }
}

#[tokio::test]
async fn test_rule_based_diversity_shannon_entropy() {
    let director = RuleBasedDirector::new();
    let sample_transcripts = [
        "Lu kerja 8 jam sehari tapi gaji segitu aja? Nih rahasianya.",
        "Kenapa banyak orang gagal saat baru mulai bisnis online?",
        "Tiga tips paling ampuh naikin retensi video tiktok lu sampai 100 persen.",
        "Jangan pernah lakuin kesalahan fatal ini waktu edit video di capcut.",
        "Kunci sukses itu bukan bakat tapi konsistensi setiap hari tanpa henti.",
    ];

    let mut family_counts: HashMap<CompositionFamily, usize> = HashMap::new();
    let mut total_beats = 0;

    for i in 0..40 {
        let text = format!("{} Variasi klip nomor {}.", sample_transcripts[i % sample_transcripts.len()], i);
        let plan = director.generate_motion_plan(&text, None).await.unwrap();
        assert!(plan.beats.len() >= 4);

        // Pastikan tidak ada 2 beat bersebelahan dengan family yang sama
        for j in 1..plan.beats.len() {
            let f1 = plan.beats[j - 1].family;
            let f2 = plan.beats[j].family;
            if f1.is_some() && f2.is_some() {
                assert_ne!(f1, f2, "Clip {}: adjacent beats {} and {} share same family", i, j - 1, j);
            }
        }

        for beat in &plan.beats {
            if let Some(f) = beat.family {
                *family_counts.entry(f).or_insert(0) += 1;
                total_beats += 1;
            }
        }
    }

    // Hitung Shannon Entropy: H = - sum(p * log2(p))
    // Maksimum entropy untuk 8 famili adalah log2(8) = 3.0 bits.
    let mut entropy = 0.0f64;
    for (_fam, count) in &family_counts {
        let p = *count as f64 / total_beats as f64;
        if p > 0.0 {
            entropy -= p * p.log2();
        }
    }

    println!("Shannon Entropy: {:.2} bits across {} beats, Family distribution: {:?}", entropy, total_beats, family_counts);
    // Kita targetkan minimal 2.2 bits dari 3.0 bits maksimum, membuktikan keragaman tinggi!
    assert!(
        entropy >= 2.2,
        "Shannon entropy {:.2} bits is too low (< 2.2 bits). Visuals are monotone!",
        entropy
    );
    assert_eq!(family_counts.len(), 8, "All 8 composition families must appear");
}
