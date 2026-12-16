//! FTS5 query interface.

use serde::Serialize;

use futapp_database::Db;

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub size: i64,
    pub kind: String,
    pub score: f64,
}

#[derive(Debug, Clone, Default)]
pub struct SearchFilters {
    pub extension: Option<String>,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
    pub limit: i64,
}

fn escape_fts(query: &str) -> String {
    // Basic FTS5 sanitization: quote the whole phrase to avoid syntax errors.
    format!("\"{}\"", query.replace('"', " "))
}

/// Searches the FTS index. Returns hits ordered by relevance.
pub async fn search(
    db: &Db,
    query: &str,
    filters: &SearchFilters,
) -> Result<Vec<SearchHit>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let fts_q = escape_fts(query.trim());
    let limit = if filters.limit > 0 {
        filters.limit
    } else {
        200
    };

    let rows = sqlx::query_as::<_, (String, String, String, i64, String, f64)>(
        "SELECT f.path, f.name, f.extension, f.size, f.kind, bm25(file_index_fts) AS score
         FROM file_index_fts f
         WHERE file_index_fts MATCH ?
         ORDER BY score
         LIMIT ?",
    )
    .bind(&fts_q)
    .bind(limit * 2) // over-fetch then filter
    .fetch_all(&db.pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut hits = Vec::new();
    for (path, name, ext, size, kind, score) in rows {
        if let Some(want) = &filters.extension {
            if !ext.eq_ignore_ascii_case(want) {
                continue;
            }
        }
        if let Some(min) = filters.min_size {
            if size < min {
                continue;
            }
        }
        if let Some(max) = filters.max_size {
            if size > max {
                continue;
            }
        }
        hits.push(SearchHit {
            path,
            name,
            extension: ext,
            size,
            kind,
            score,
        });
        if hits.len() as i64 >= limit {
            break;
        }
    }
    Ok(hits)
}

/// Records a query in search history.
pub async fn record_history(db: &Db, query: &str) -> Result<(), String> {
    sqlx::query("INSERT INTO search_history (query) VALUES (?)")
        .bind(query)
        .execute(&db.pool)
        .await
        .map_err(|e| e.to_string())?;
    // Keep only the last 100 entries.
    sqlx::query(
        "DELETE FROM search_history WHERE id NOT IN (SELECT id FROM search_history ORDER BY used_at DESC LIMIT 100)",
    )
    .execute(&db.pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn recent_history(db: &Db, limit: i64) -> Result<Vec<String>, String> {
    let rows = sqlx::query_scalar::<_, String>(
        "SELECT query FROM search_history GROUP BY query ORDER BY MAX(used_at) DESC LIMIT ?",
    )
    .bind(limit)
    .fetch_all(&db.pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(rows)
}
