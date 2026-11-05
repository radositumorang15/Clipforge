use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;
use std::sync::Arc;
use uuid::Uuid;

use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ListTemplatesQuery {
    pub status: Option<String>,
    pub family: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SaveTemplateRequest {
    pub name: String,
    pub signature: String,
    pub family: String,
    pub status: Option<String>,
    pub slots: Option<serde_json::Value>,
    pub custom: Option<serde_json::Value>,
    pub axes: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTemplateRequest {
    pub name: Option<String>,
    pub status: Option<String>,
    pub usage_increment: Option<bool>,
}

pub async fn list_motion_templates_handler(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ListTemplatesQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let rows = sqlx::query(
        r#"SELECT id, name, signature, family, status, slots, custom, axes, usage_count, exploration_weight, created_at, updated_at
           FROM motion_templates
           WHERE ($1::text IS NULL OR status = $1)
             AND ($2::text IS NULL OR family = $2)
           ORDER BY (CASE WHEN status = 'favorite' THEN 1 WHEN status = 'saved' THEN 2 ELSE 3 END),
                    usage_count DESC, created_at DESC"#,
    )
    .bind(query.status)
    .bind(query.family)
    .fetch_all(&state.pool)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Gagal membaca motion templates: {}", e) })),
        )
    })?;

    let templates: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<Uuid, _>("id"),
                "name": r.get::<String, _>("name"),
                "signature": r.get::<String, _>("signature"),
                "family": r.get::<String, _>("family"),
                "status": r.get::<String, _>("status"),
                "slots": r.get::<serde_json::Value, _>("slots"),
                "custom": r.get::<serde_json::Value, _>("custom"),
                "axes": r.get::<serde_json::Value, _>("axes"),
                "usage_count": r.get::<i32, _>("usage_count"),
                "exploration_weight": r.get::<f64, _>("exploration_weight"),
                "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
            })
        })
        .collect();

    Ok(Json(json!({ "templates": templates })))
}

pub async fn save_motion_template_handler(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SaveTemplateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let status = payload.status.unwrap_or_else(|| "saved".to_string());
    let slots = payload.slots.unwrap_or_else(|| json!({}));
    let custom = payload.custom.unwrap_or_else(|| json!({}));
    let axes = payload.axes.unwrap_or_else(|| json!({}));

    let row = sqlx::query(
        r#"INSERT INTO motion_templates (name, signature, family, status, slots, custom, axes, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, now())
           ON CONFLICT (signature) DO UPDATE
           SET name = EXCLUDED.name,
               status = EXCLUDED.status,
               slots = EXCLUDED.slots,
               custom = EXCLUDED.custom,
               axes = EXCLUDED.axes,
               updated_at = now()
           RETURNING id, name, signature, status"#,
    )
    .bind(payload.name)
    .bind(payload.signature)
    .bind(payload.family)
    .bind(status)
    .bind(slots)
    .bind(custom)
    .bind(axes)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Gagal menyimpan template: {}", e) })),
        )
    })?;

    Ok(Json(json!({
        "id": row.get::<Uuid, _>("id"),
        "name": row.get::<String, _>("name"),
        "signature": row.get::<String, _>("signature"),
        "status": row.get::<String, _>("status"),
    })))
}

pub async fn update_motion_template_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateTemplateRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if let Some(inc) = payload.usage_increment {
        if inc {
            let _ = sqlx::query("UPDATE motion_templates SET usage_count = usage_count + 1 WHERE id = $1")
                .bind(id)
                .execute(&state.pool)
                .await;
        }
    }

    if payload.name.is_some() || payload.status.is_some() {
        sqlx::query(
            r#"UPDATE motion_templates
               SET name = COALESCE($1, name),
                   status = COALESCE($2, status),
                   updated_at = now()
               WHERE id = $3"#,
        )
        .bind(payload.name)
        .bind(payload.status)
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Gagal mengupdate template: {}", e) })),
            )
        })?;
    }

    Ok(Json(json!({ "success": true })))
}

pub async fn delete_motion_template_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    sqlx::query("DELETE FROM motion_templates WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Gagal menghapus template: {}", e) })),
            )
        })?;

    Ok(Json(json!({ "deleted": true })))
}
