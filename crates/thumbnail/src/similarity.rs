use crate::models::{
    NormalizedRect, SimilarityReport, ThumbnailDocument, ThumbnailLayerType, ThumbnailSignature,
};
use chrono::Utc;

/// Build a comparable signature from a ThumbnailDocument and its underlying frame metrics.
pub fn build_signature(
    doc: &ThumbnailDocument,
    dhash: u64,
    dominant_colors: Vec<[u8; 3]>,
) -> ThumbnailSignature {
    let face_rect = doc
        .layers
        .iter()
        .find(|l| l.visible && l.layer_type == ThumbnailLayerType::FacecamCrop)
        .map(|l| NormalizedRect {
            x: l.x,
            y: l.y,
            width: l.width,
            height: l.height,
        });

    let text_rect = doc
        .layers
        .iter()
        .find(|l| l.visible && l.layer_type == ThumbnailLayerType::Text)
        .map(|l| NormalizedRect {
            x: l.x,
            y: l.y,
            width: l.width,
            height: l.height,
        });

    let hook_text = doc
        .layers
        .iter()
        .find(|l| l.visible && l.layer_type == ThumbnailLayerType::Text)
        .and_then(|l| l.text.clone());

    let pack = doc
        .template_id
        .as_deref()
        .and_then(|id| id.split('_').next())
        .map(str::to_string);

    ThumbnailSignature {
        document_id: doc.document_id.clone(),
        dhash,
        dominant_colors,
        template_id: doc.template_id.clone(),
        pack,
        face_rect,
        text_rect,
        hook_text,
        created_at: Utc::now(),
    }
}

/// Compare a candidate signature against historical thumbnails (PRD §16).
pub fn evaluate_similarity(
    candidate: &ThumbnailSignature,
    history: &[ThumbnailSignature],
) -> SimilarityReport {
    let peers: Vec<&ThumbnailSignature> = history
        .iter()
        .filter(|h| h.document_id != candidate.document_id)
        .collect();

    if peers.is_empty() {
        return SimilarityReport::default();
    }

    let mut max_score: f64 = 0.0;
    let mut best_reasons: Vec<String> = Vec::new();
    let mut best_suggestions: Vec<String> = Vec::new();

    for past in &peers {
        let mut score = 0.0;
        let mut reasons = Vec::new();
        let mut suggestions = Vec::new();

        // 1. Background / visual perceptual similarity (0..40 pts)
        let hamming = (candidate.dhash ^ past.dhash).count_ones() as f64;
        let visual_sim = (1.0 - (hamming / 64.0)).clamp(0.0, 1.0);
        if visual_sim > 0.72 {
            score += visual_sim * 40.0;
            reasons.push("Background frame looks visually close to a previous thumbnail".to_string());
            suggestions.push("Pick a different timestamp or gameplay action frame".to_string());
        } else {
            score += visual_sim * 20.0;
        }

        // 2. Dominant color similarity (0..20 pts)
        let color_sim = color_palette_similarity(&candidate.dominant_colors, &past.dominant_colors);
        score += color_sim * 20.0;
        if color_sim > 0.80 {
            reasons.push("Dominant color palette is very similar to recent uploads".to_string());
            suggestions.push("Change accent color or hook style".to_string());
        }

        // 3. Template / layout similarity (0..20 pts)
        if candidate.template_id.is_some() && candidate.template_id == past.template_id {
            score += 20.0;
            reasons.push("Uses the exact same template as a previous thumbnail".to_string());
            suggestions.push("Use gameplay-focused layout instead of reaction layout".to_string());
        } else if candidate.pack.is_some() && candidate.pack == past.pack {
            score += 10.0;
        }

        // 4. Facecam & text placement overlap (0..20 pts)
        let face_iou = rect_iou(candidate.face_rect.as_ref(), past.face_rect.as_ref());
        let text_iou = rect_iou(candidate.text_rect.as_ref(), past.text_rect.as_ref());
        score += (face_iou * 10.0) + (text_iou * 10.0);
        if face_iou > 0.65 {
            reasons.push("Facecam crop is in almost the same position".to_string());
            suggestions.push("Try moving facecam to the opposite side".to_string());
        }
        if text_iou > 0.65 {
            reasons.push("Headline text placement overlaps previous thumbnails".to_string());
        }

        if score > max_score {
            max_score = score;
            best_reasons = reasons;
            best_suggestions = suggestions;
        }
    }

    let final_score = max_score.round().clamp(0.0, 100.0) as u8;
    let severity = match final_score {
        0..=34 => "low",
        35..=59 => "medium",
        60..=79 => "high",
        _ => "very_high",
    }
    .to_string();

    if final_score >= 60 && best_reasons.is_empty() {
        best_reasons.push(format!(
            "Overall composition resembles your last {} thumbnails",
            peers.len()
        ));
    }
    if final_score >= 35 && best_suggestions.is_empty() {
        best_suggestions.push("Try switching template category or adjusting accent colors".to_string());
    }

    SimilarityReport {
        score: final_score,
        severity,
        reasons: best_reasons,
        suggestions: best_suggestions,
        compared_count: peers.len(),
    }
}

fn color_palette_similarity(a: &[[u8; 3]], b: &[[u8; 3]]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut total = 0.0;
    for ca in a {
        let min_dist = b
            .iter()
            .map(|cb| {
                let dr = (ca[0] as f64 - cb[0] as f64) / 255.0;
                let dg = (ca[1] as f64 - cb[1] as f64) / 255.0;
                let db = (ca[2] as f64 - cb[2] as f64) / 255.0;
                ((dr * dr + dg * dg + db * db) / 3.0).sqrt()
            })
            .fold(1.0_f64, f64::min);
        total += 1.0 - min_dist;
    }
    (total / a.len() as f64).clamp(0.0, 1.0)
}

fn rect_iou(a: Option<&NormalizedRect>, b: Option<&NormalizedRect>) -> f64 {
    let (Some(ra), Some(rb)) = (a, b) else {
        return 0.0;
    };
    let x1 = ra.x.max(rb.x);
    let y1 = ra.y.max(rb.y);
    let x2 = (ra.x + ra.width).min(rb.x + rb.width);
    let y2 = (ra.y + ra.height).min(rb.y + rb.height);
    if x2 <= x1 || y2 <= y1 {
        return 0.0;
    }
    let inter = (x2 - x1) * (y2 - y1);
    let union = (ra.width * ra.height) + (rb.width * rb.height) - inter;
    if union <= 0.0 {
        0.0
    } else {
        (inter / union).clamp(0.0, 1.0)
    }
}
