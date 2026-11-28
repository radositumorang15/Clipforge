use crate::models::{HookSuggestionItem, HookSuggestionRequest};

/// Generate grounded, short, readable thumbnail hook text candidates across all 7 PRD types:
/// dramatic, mystery, funny, emotional, reaction, short_direct, series_part.
pub fn generate_hook_suggestions(req: &HookSuggestionRequest) -> Vec<HookSuggestionItem> {
    let is_id = !req.language.eq_ignore_ascii_case("en");
    let keywords = extract_focus_keywords(
        req.title.as_deref(),
        req.transcript.as_deref(),
        req.highlight_reason.as_deref(),
        req.clip_context.as_deref(),
    );
    let subject = keywords.first().cloned().unwrap_or_else(|| {
        if is_id {
            "MOMEN INI".to_string()
        } else {
            "THIS MOMENT".to_string()
        }
    });
    let cat = req.category.as_deref().unwrap_or("gaming").to_lowercase();

    if is_id {
        let short_subj = shorten_hook(&subject, 2);
        let mut out = vec![
            HookSuggestionItem {
                hook_type: "dramatic".to_string(),
                text: "NYARIS MATI!".to_string(),
                rationale: "Hook aksi singkat bertegangan tinggi".to_string(),
            },
            HookSuggestionItem {
                hook_type: "reaction".to_string(),
                text: format!("KENA {}?!", short_subj),
                rationale: "Hook reaksi langsung ke subjek klip".to_string(),
            },
            HookSuggestionItem {
                hook_type: "funny".to_string(),
                text: "KOK BISA?!".to_string(),
                rationale: "Reaksi singkat untuk momen tak terduga".to_string(),
            },
            HookSuggestionItem {
                hook_type: "short_direct".to_string(),
                text: "MOMEN PALING GILA!".to_string(),
                rationale: "Hook klimaks singkat & mudah terbaca".to_string(),
            },
            HookSuggestionItem {
                hook_type: "mystery".to_string(),
                text: format!("MISTERI {}...", short_subj),
                rationale: "Memicu rasa penasaran tanpa klaim palsu".to_string(),
            },
            HookSuggestionItem {
                hook_type: "emotional".to_string(),
                text: "GAGAL TOTAL!".to_string(),
                rationale: "Kontras emosional yang kuat dan singkat".to_string(),
            },
            HookSuggestionItem {
                hook_type: "series_part".to_string(),
                text: "PART 1".to_string(),
                rationale: "Penanda seri episode".to_string(),
            },
        ];
        if cat.contains("podcast") || cat.contains("commentary") {
            out[0].text = "FAKTA MENGEJUTKAN".to_string();
            out[2].text = "SERIUS?!".to_string();
            out[3].text = "HAL INI SALAH".to_string();
        } else if cat.contains("story") {
            out[0].text = "SEMUANYA BERUBAH".to_string();
            out[3].text = "TAK TERDUGA!".to_string();
            out[5].text = "AKU MENINGGALKANNYA...".to_string();
        }
        out
    } else {
        let mut out = vec![
            HookSuggestionItem {
                hook_type: "dramatic".to_string(),
                text: format!("{} WENT WRONG", subject),
                rationale: "High-stakes hook grounded in clip context".to_string(),
            },
            HookSuggestionItem {
                hook_type: "mystery".to_string(),
                text: format!("SECRET OF {}...", subject),
                rationale: "Curiosity gap without fabricated claims".to_string(),
            },
            HookSuggestionItem {
                hook_type: "funny".to_string(),
                text: "NO WAY THIS HAPPENED".to_string(),
                rationale: "Playful reaction hook".to_string(),
            },
            HookSuggestionItem {
                hook_type: "emotional".to_string(),
                text: "I DIDN'T EXPECT THIS".to_string(),
                rationale: "Emotional reaction framing".to_string(),
            },
            HookSuggestionItem {
                hook_type: "reaction".to_string(),
                text: "WAIT WHAT?!".to_string(),
                rationale: "Punchy 2-word reaction".to_string(),
            },
            HookSuggestionItem {
                hook_type: "short_direct".to_string(),
                text: shorten_hook(&subject, 3),
                rationale: "Maximum readability at small mobile sizes".to_string(),
            },
            HookSuggestionItem {
                hook_type: "series_part".to_string(),
                text: "PART 1".to_string(),
                rationale: "Series episode marker".to_string(),
            },
        ];
        if cat.contains("podcast") || cat.contains("commentary") {
            out[2].text = "HOT TAKE".to_string();
            out[3].text = "THE REAL TRUTH".to_string();
        }
        out
    }
}

fn extract_focus_keywords(
    title: Option<&str>,
    transcript: Option<&str>,
    reason: Option<&str>,
    context: Option<&str>,
) -> Vec<String> {
    let stopwords = [
        "dan", "yang", "di", "ke", "dari", "ini", "itu", "untuk", "dengan", "pada", "adalah",
        "the", "and", "for", "with", "this", "that", "from", "into", "clip", "video",
    ];
    let combined = [title, reason, context, transcript]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");

    let mut words = Vec::new();
    for raw in combined.split(|c: char| !c.is_alphanumeric()) {
        let w = raw.trim();
        if w.len() < 4 || w.len() > 14 {
            continue;
        }
        let lower = w.to_lowercase();
        if stopwords.contains(&lower.as_str()) {
            continue;
        }
        let upper = w.to_uppercase();
        if !words.contains(&upper) {
            words.push(upper);
        }
        if words.len() >= 4 {
            break;
        }
    }
    words
}

fn shorten_hook(text: &str, max_words: usize) -> String {
    text.split_whitespace()
        .take(max_words)
        .collect::<Vec<_>>()
        .join(" ")
}
