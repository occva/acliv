use std::collections::HashSet;

use rusqlite::{params, params_from_iter, Connection, OptionalExtension};

use super::error::SearchIndexError;
use super::tokenizer;
use super::types::{
    IndexedMessage, IndexedProjectOption, IndexedSession, IndexedSourceSnapshot,
    IndexedStartupSnapshot, MessagePage, MessageWindow, PagedIndexedSessionsResult,
    SearchContentResult, SearchFragmentHit,
};

#[derive(Debug, Clone)]
struct InternalSearchHit {
    message_id: i64,
    score: f64,
    sort_ts: i64,
    hit: SearchFragmentHit,
}

const VISIBLE_SESSION_CONDITION: &str = r#"
(
  COALESCE(sess.message_count, 0) > 0
)
"#;
const SNIPPET_WINDOW_CHARS: i64 = 120;
const SNIPPET_CONTEXT_CHARS: i64 = 20;

pub fn empty_sessions_page() -> PagedIndexedSessionsResult {
    PagedIndexedSessionsResult {
        total_count: 0,
        items: Vec::new(),
    }
}

pub fn empty_search_result() -> SearchContentResult {
    SearchContentResult {
        total_count: 0,
        hits: Vec::new(),
    }
}

pub fn list_sessions(
    connection: &Connection,
    limit: usize,
    provider_id: Option<&str>,
) -> Result<Vec<IndexedSession>, String> {
    let mut sql = String::from(
        r#"
        SELECT
          src.name,
          sess.provider_session_id,
          sess.source_path,
          sess.title,
          sess.summary,
          sess.resume_command,
          sess.cwd,
          sess.model,
          proj.display_path,
          proj.display_name,
          sess.created_at,
          sess.last_active_at,
          sess.message_count,
          sess.has_tool_use,
          sess.archived,
          sess.tokens_used,
          sess.source_missing
        FROM sessions sess
        JOIN sources src ON src.id = sess.source_id
        JOIN projects proj ON proj.id = sess.project_id
        "#,
    );

    sql.push_str(&format!(" WHERE {VISIBLE_SESSION_CONDITION}"));

    let mut params: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(provider_id) = provider_id.filter(|value| !value.trim().is_empty()) {
        sql.push_str(" AND src.name = ?");
        params.push(provider_id.to_string().into());
    }

    sql.push_str(" ORDER BY sess.last_active_at DESC, sess.created_at DESC, sess.id DESC LIMIT ?");
    params.push(i64::try_from(limit).unwrap_or(i64::MAX).into());

    let mut stmt = connection
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare indexed session query: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(IndexedSession {
                provider_id: row.get(0)?,
                session_id: row.get(1)?,
                source_path: row.get(2)?,
                title: row.get(3)?,
                summary: row.get(4)?,
                resume_command: row.get(5)?,
                cwd: row.get(6)?,
                model: row.get(7)?,
                project: row.get(8)?,
                project_name: row.get(9)?,
                created_at: row.get(10)?,
                last_active_at: row.get(11)?,
                message_count: row.get(12)?,
                has_tool_use: row.get::<_, bool>(13)?,
                archived: row.get::<_, Option<bool>>(14)?.unwrap_or(false),
                tokens_used: row.get(15)?,
                source_missing: row.get(16)?,
            })
        })
        .map_err(|e| format!("Failed to execute indexed session query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read indexed sessions: {e}"))
}

pub fn list_sessions_page(
    connection: &Connection,
    limit: usize,
    offset: usize,
    provider_id: Option<&str>,
    project_path: Option<&str>,
) -> Result<PagedIndexedSessionsResult, String> {
    let mut conditions: Vec<String> = Vec::new();
    let mut filter_params: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(provider_id) = provider_id.filter(|value| !value.trim().is_empty()) {
        conditions.push("src.name = ?".to_string());
        filter_params.push(provider_id.to_string().into());
    }

    if let Some(project_path) = project_path.filter(|value| !value.trim().is_empty()) {
        conditions.push("proj.display_path = ?".to_string());
        filter_params.push(project_path.to_string().into());
    }

    let where_clause = if conditions.is_empty() {
        format!(" WHERE {VISIBLE_SESSION_CONDITION}")
    } else {
        format!(
            " WHERE {VISIBLE_SESSION_CONDITION} AND {}",
            conditions.join(" AND ")
        )
    };

    let count_sql = format!(
        r#"
        SELECT COUNT(*)
        FROM sessions sess
        JOIN sources src ON src.id = sess.source_id
        JOIN projects proj ON proj.id = sess.project_id
        {where_clause}
        "#
    );
    let total_count = connection
        .query_row(&count_sql, params_from_iter(filter_params.iter()), |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|e| format!("Failed to count paged indexed sessions: {e}"))?;

    let sql = format!(
        r#"
        SELECT
          src.name,
          sess.provider_session_id,
          sess.source_path,
          sess.title,
          sess.summary,
          sess.resume_command,
          sess.cwd,
          sess.model,
          proj.display_path,
          proj.display_name,
          sess.created_at,
          sess.last_active_at,
          sess.message_count,
          sess.has_tool_use,
          sess.archived,
          sess.tokens_used,
          sess.source_missing
        FROM sessions sess
        JOIN sources src ON src.id = sess.source_id
        JOIN projects proj ON proj.id = sess.project_id
        {where_clause}
        ORDER BY sess.last_active_at DESC, sess.created_at DESC, sess.id DESC
        LIMIT ? OFFSET ?
        "#
    );

    let mut params = filter_params;
    params.push(i64::try_from(limit).unwrap_or(i64::MAX).into());
    params.push(i64::try_from(offset).unwrap_or(i64::MAX).into());

    let mut stmt = connection
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare paged indexed session query: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(IndexedSession {
                provider_id: row.get(0)?,
                session_id: row.get(1)?,
                source_path: row.get(2)?,
                title: row.get(3)?,
                summary: row.get(4)?,
                resume_command: row.get(5)?,
                cwd: row.get(6)?,
                model: row.get(7)?,
                project: row.get(8)?,
                project_name: row.get(9)?,
                created_at: row.get(10)?,
                last_active_at: row.get(11)?,
                message_count: row.get(12)?,
                has_tool_use: row.get::<_, bool>(13)?,
                archived: row.get::<_, Option<bool>>(14)?.unwrap_or(false),
                tokens_used: row.get(15)?,
                source_missing: row.get(16)?,
            })
        })
        .map_err(|e| format!("Failed to execute paged indexed session query: {e}"))?;

    let items = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read paged indexed sessions: {e}"))?;

    Ok(PagedIndexedSessionsResult { total_count, items })
}

pub fn list_projects(
    connection: &Connection,
    provider_id: Option<&str>,
) -> Result<Vec<IndexedProjectOption>, String> {
    let mut sql = String::from(
        r#"
        SELECT
          proj.display_path,
          MAX(proj.display_name) AS project_name,
          COUNT(sess.id) AS sessions_count
        FROM projects proj
        JOIN sources src ON src.id = proj.source_id
        LEFT JOIN sessions sess ON sess.project_id = proj.id
          AND "#,
    );
    sql.push_str(VISIBLE_SESSION_CONDITION);

    let mut params: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(provider_id) = provider_id.filter(|value| !value.trim().is_empty()) {
        sql.push_str(" WHERE src.name = ?");
        params.push(provider_id.to_string().into());
    }

    sql.push_str(
        " GROUP BY proj.display_path HAVING COUNT(sess.id) > 0 ORDER BY sessions_count DESC, project_name ASC",
    );

    let mut stmt = connection
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare indexed project query: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(IndexedProjectOption {
                project: row.get(0)?,
                project_name: row.get(1)?,
                sessions_count: row.get(2)?,
            })
        })
        .map_err(|e| format!("Failed to execute indexed project query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read indexed projects: {e}"))
}

pub fn list_visible_source_ids(connection: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = connection
        .prepare(&format!(
            r#"
            SELECT DISTINCT src.name
            FROM sessions sess
            JOIN sources src ON src.id = sess.source_id
            WHERE {VISIBLE_SESSION_CONDITION}
            ORDER BY src.name
            "#
        ))
        .map_err(|e| format!("Failed to prepare indexed source query: {e}"))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| format!("Failed to execute indexed source query: {e}"))?;
    let mut ids = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read indexed sources: {e}"))?;
    let priority: Vec<&str> = crate::paths::provider_ids().collect();
    let rank = |id: &str| {
        priority
            .iter()
            .position(|candidate| *candidate == id)
            .unwrap_or(priority.len())
    };
    ids.sort_by(|left, right| rank(left).cmp(&rank(right)).then_with(|| left.cmp(right)));
    Ok(ids)
}

/// Read the first screen snapshot in one short read transaction. The selected
/// source is the requested preference when present, otherwise the first source
/// with visible sessions in provider priority order.
pub(crate) fn startup_snapshot(
    connection: &Connection,
    preferred_source: Option<&str>,
) -> Result<IndexedStartupSnapshot, String> {
    let transaction = connection
        .unchecked_transaction()
        .map_err(|e| format!("Failed to start startup snapshot transaction: {e}"))?;
    let source_ids = list_visible_source_ids(&transaction)?;
    let source_id = preferred_source
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| source_ids.first().cloned());
    let (projects, sessions) = match source_id.as_deref() {
        Some(source_id) => (
            list_projects(&transaction, Some(source_id))?,
            list_sessions(&transaction, usize::MAX, Some(source_id))?,
        ),
        None => (Vec::new(), Vec::new()),
    };
    Ok(IndexedStartupSnapshot {
        source_id,
        source_ids,
        projects,
        sessions,
    })
}

pub(crate) fn source_snapshot(
    connection: &Connection,
    provider_id: &str,
) -> Result<IndexedSourceSnapshot, String> {
    let transaction = connection
        .unchecked_transaction()
        .map_err(|e| format!("Failed to start source snapshot transaction: {e}"))?;
    let sessions = list_sessions(&transaction, usize::MAX, Some(provider_id))?;
    Ok(IndexedSourceSnapshot {
        provider_id: provider_id.to_string(),
        sessions,
    })
}

pub fn list_sessions_by_source_paths(
    connection: &Connection,
    provider_id: &str,
    source_paths: &[String],
) -> Result<Vec<IndexedSession>, String> {
    let filtered_paths = source_paths
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    if filtered_paths.is_empty() {
        return Ok(Vec::new());
    }

    let placeholders = std::iter::repeat_n("?", filtered_paths.len())
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        r#"
        SELECT
          src.name,
          sess.provider_session_id,
          sess.source_path,
          sess.title,
          sess.summary,
          sess.resume_command,
          sess.cwd,
          sess.model,
          proj.display_path,
          proj.display_name,
          sess.created_at,
          sess.last_active_at,
          sess.message_count,
          sess.has_tool_use,
          sess.archived,
          sess.tokens_used,
          sess.source_missing
        FROM sessions sess
        JOIN sources src ON src.id = sess.source_id
        JOIN projects proj ON proj.id = sess.project_id
        WHERE src.name = ?
          AND {VISIBLE_SESSION_CONDITION}
          AND sess.source_path IN ({placeholders})
        ORDER BY sess.last_active_at DESC, sess.created_at DESC, sess.id DESC
        "#
    );

    let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(filtered_paths.len() + 1);
    params.push(provider_id.to_string().into());
    params.extend(filtered_paths.into_iter().map(Into::into));

    let mut stmt = connection
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare indexed source-path query: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok(IndexedSession {
                provider_id: row.get(0)?,
                session_id: row.get(1)?,
                source_path: row.get(2)?,
                title: row.get(3)?,
                summary: row.get(4)?,
                resume_command: row.get(5)?,
                cwd: row.get(6)?,
                model: row.get(7)?,
                project: row.get(8)?,
                project_name: row.get(9)?,
                created_at: row.get(10)?,
                last_active_at: row.get(11)?,
                message_count: row.get(12)?,
                has_tool_use: row.get::<_, bool>(13)?,
                archived: row.get::<_, Option<bool>>(14)?.unwrap_or(false),
                tokens_used: row.get(15)?,
                source_missing: row.get(16)?,
            })
        })
        .map_err(|e| format!("Failed to execute indexed source-path query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read indexed source-path sessions: {e}"))
}

fn lookup_session_id(
    connection: &Connection,
    provider_id: &str,
    source_path: &str,
) -> Result<i64, SearchIndexError> {
    connection
        .query_row(
            r#"
            SELECT sess.id
            FROM sessions sess
            JOIN sources src ON src.id = sess.source_id
            WHERE src.name = ? AND sess.source_path = ?
            "#,
            params![provider_id, source_path],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| SearchIndexError::internal(format!("Failed to look up indexed session: {e}")))?
        .ok_or_else(|| {
            SearchIndexError::not_found(format!(
                "Indexed session not found for {provider_id}:{source_path}"
            ))
        })
}

macro_rules! visible_messages {
    ($range:literal) => {
        concat!(
            "SELECT msg_uuid, parent_uuid, role, kind, name, call_id, content_text, ts,
                    is_sidechain, tool_names, model, is_error, truncated, seq
             FROM messages WHERE session_id = ? AND COALESCE(is_sidechain, 0) = 0 ",
            $range
        )
    };
}

fn read_message(row: &rusqlite::Row<'_>) -> rusqlite::Result<IndexedMessage> {
    Ok(IndexedMessage {
        msg_uuid: row.get(0)?,
        parent_uuid: row.get(1)?,
        role: row.get(2)?,
        kind: row.get(3)?,
        name: row.get(4)?,
        call_id: row.get(5)?,
        content: row.get(6)?,
        ts: row.get(7)?,
        is_sidechain: row.get(8)?,
        tool_names: serde_json::from_str(&row.get::<_, String>(9)?).unwrap_or_default(),
        model: row.get(10)?,
        is_error: row.get(11)?,
        truncated: row.get(12)?,
        seq: row.get(13)?,
    })
}

pub fn get_session_messages(
    connection: &Connection,
    provider_id: &str,
    source_path: &str,
) -> Result<Vec<IndexedMessage>, SearchIndexError> {
    let session_id = lookup_session_id(connection, provider_id, source_path)?;
    let mut stmt = connection
        .prepare(visible_messages!("ORDER BY seq"))
        .map_err(|e| {
            SearchIndexError::internal(format!("Failed to prepare indexed message query: {e}"))
        })?;
    let rows = stmt.query_map([session_id], read_message).map_err(|e| {
        SearchIndexError::internal(format!("Failed to execute indexed message query: {e}"))
    })?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| SearchIndexError::internal(format!("Failed to read indexed messages: {e}")))
}

// Each range selects one extra row to detect continuation without decoding its content.
fn append_range(
    connection: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    count: usize,
    items: &mut Vec<IndexedMessage>,
) -> Result<bool, SearchIndexError> {
    let read_error = |e| SearchIndexError::internal(format!("Failed to read indexed messages: {e}"));
    let mut stmt = connection.prepare(sql).map_err(read_error)?;
    let mut rows = stmt.query(params).map_err(read_error)?;
    for _ in 0..count {
        let Some(row) = rows.next().map_err(read_error)? else {
            return Ok(false);
        };
        items.push(read_message(row).map_err(read_error)?);
    }
    Ok(rows.next().map_err(read_error)?.is_some())
}

pub(super) fn get_message_window(
    connection: &Connection,
    provider_id: &str,
    source_path: &str,
    window: MessageWindow,
) -> Result<MessagePage, SearchIndexError> {
    let capacity = match window {
        MessageWindow::Tail(count @ 1..=50) => count,
        MessageWindow::Tail(_) => return Err("tail must be between 1 and 50".into()),
        MessageWindow::Around { before, after, .. } if before <= 20 && after <= 20 => {
            before + 1 + after
        }
        MessageWindow::Around { .. } => return Err("before and after must be at most 20".into()),
    };
    let session_id = lookup_session_id(connection, provider_id, source_path)?;
    let mut items = Vec::with_capacity(capacity);
    let (has_earlier, has_later) = match window {
        MessageWindow::Tail(count) => {
            let earlier = append_range(
                connection,
                visible_messages!("ORDER BY seq DESC LIMIT ?"),
                params![session_id, count + 1],
                count,
                &mut items,
            )?;
            items.reverse();
            (earlier, false)
        }
        MessageWindow::Around { seq, before, after } => {
            let earlier = append_range(
                connection,
                visible_messages!("AND seq <= ? ORDER BY seq DESC LIMIT ?"),
                params![session_id, seq, before + 2],
                before + 1,
                &mut items,
            )?;
            if items.first().map(|message| message.seq) != Some(seq) {
                return Err(SearchIndexError::not_found(format!(
                    "Indexed message not found at seq {seq}"
                )));
            }
            items.reverse();
            let later = append_range(
                connection,
                visible_messages!("AND seq > ? ORDER BY seq LIMIT ?"),
                params![session_id, seq, after + 1],
                after,
                &mut items,
            )?;
            (earlier, later)
        }
    };
    Ok(MessagePage {
        items,
        has_earlier,
        has_later,
    })
}

pub fn search_content(
    connection: &Connection,
    query: &str,
    limit: usize,
    provider_id: Option<&str>,
    since_ts: Option<i64>,
    project_path: Option<&str>,
    sort_by: Option<&str>,
) -> Result<SearchContentResult, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(SearchContentResult {
            total_count: 0,
            hits: Vec::new(),
        });
    }

    let fts_result = search_content_fts(
        connection,
        trimmed,
        limit,
        provider_id,
        since_ts,
        project_path,
        sort_by,
    )?;

    if !tokenizer::should_run_substring_fallback(trimmed, fts_result.total_count) {
        return Ok(finalize_search_result(
            fts_result.total_count,
            fts_result.hits,
        ));
    }

    let fallback_result = search_content_substring(
        connection,
        trimmed,
        limit,
        provider_id,
        since_ts,
        project_path,
    )?;

    Ok(finalize_search_result(
        fallback_result.total_count,
        merge_search_hits(fts_result.hits, fallback_result.hits, limit, sort_by),
    ))
}

fn compute_candidate_limit(limit: usize, has_structured_filters: bool) -> usize {
    let floor = if has_structured_filters { 200 } else { 100 };
    let multiplier = if has_structured_filters { 24 } else { 12 };
    limit.saturating_mul(multiplier).max(floor)
}

fn build_snippet_probe_params(query: &str) -> (String, String, i64) {
    let probe = tokenizer::best_snippet_probe(query).unwrap_or_default();
    let folded = if probe.is_ascii() {
        probe.to_ascii_lowercase()
    } else {
        probe.clone()
    };
    let is_ascii = if probe.is_ascii() { 1 } else { 0 };
    (probe, folded, is_ascii)
}

fn build_snippet_source_sql() -> String {
    format!(
        r#"
        CASE
          WHEN snippet_probe = '' THEN
            CASE
              WHEN content_len > {window} THEN substr(content_text, 1, {window}) || '…'
              ELSE content_text
            END
          WHEN snippet_pos > 0 THEN
            (CASE WHEN snippet_pos > {context_plus_one} THEN '…' ELSE '' END) ||
            substr(
              content_text,
              CASE WHEN snippet_pos > {context} THEN snippet_pos - {context} ELSE 1 END,
              {window}
            ) ||
            (CASE
              WHEN content_len > (
                CASE
                  WHEN snippet_pos > {context} THEN snippet_pos - {context} + {window} - 1
                  ELSE {window}
                END
              ) THEN '…'
              ELSE ''
            END)
          ELSE
            CASE
              WHEN content_len > {window} THEN substr(content_text, 1, {window}) || '…'
              ELSE content_text
            END
        END
        "#,
        window = SNIPPET_WINDOW_CHARS,
        context = SNIPPET_CONTEXT_CHARS,
        context_plus_one = SNIPPET_CONTEXT_CHARS + 1,
    )
}

fn search_content_fts(
    connection: &Connection,
    query: &str,
    limit: usize,
    provider_id: Option<&str>,
    since_ts: Option<i64>,
    project_path: Option<&str>,
    sort_by: Option<&str>,
) -> Result<SearchContentResultInternal, String> {
    let fts_query = tokenizer::build_fts_query(query);
    let (snippet_probe, snippet_probe_folded, snippet_probe_is_ascii) =
        build_snippet_probe_params(query);
    let snippet_source_sql = build_snippet_source_sql();
    let has_structured_filters = provider_id
        .filter(|value| !value.trim().is_empty())
        .is_some()
        || since_ts.is_some()
        || project_path
            .filter(|value| !value.trim().is_empty())
            .is_some();
    let candidate_limit = compute_candidate_limit(limit, has_structured_filters);
    let (structured_conditions, structured_params) =
        build_structured_conditions(provider_id, since_ts, project_path);

    let mut count_conditions = vec!["messages_fts MATCH ?".to_string()];
    count_conditions.extend(structured_conditions.iter().cloned());

    let mut count_params: Vec<rusqlite::types::Value> = vec![fts_query.clone().into()];
    count_params.extend(structured_params.iter().cloned());

    let count_sql = format!(
        r#"
        SELECT COUNT(*)
        FROM messages_fts
        JOIN messages msg ON msg.id = messages_fts.rowid
        JOIN sessions sess ON sess.id = msg.session_id
        JOIN projects proj ON proj.id = sess.project_id
        JOIN sources src ON src.id = sess.source_id
        WHERE {}
        "#,
        count_conditions.join(" AND ")
    );
    let total_count = connection
        .query_row(&count_sql, params_from_iter(count_params.iter()), |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|e| format!("Failed to count content search results: {e}"))?;

    let ranked_order_by = if matches!(sort_by, Some("recent")) {
        "sort_ts DESC, matched.score ASC"
    } else {
        "matched.score ASC, sort_ts DESC"
    };
    let final_order_by = if matches!(sort_by, Some("recent")) {
        "sort_ts DESC, score ASC"
    } else {
        "score ASC, sort_ts DESC"
    };
    let structured_clause = structured_conditions.join(" AND ");

    let sql = format!(
        r#"
        WITH matched_messages AS (
          SELECT
            rowid AS message_id,
            bm25(messages_fts) AS score
          FROM messages_fts
          WHERE messages_fts MATCH ?
          ORDER BY score ASC
          LIMIT ?
        ),
        snippet_config AS (
          SELECT
            ? AS snippet_probe,
            ? AS snippet_probe_folded,
            ? AS snippet_probe_is_ascii
        ),
        ranked_messages AS (
          SELECT
            matched.message_id,
            matched.score,
            COALESCE(msg.ts, sess.last_active_at, sess.created_at, 0) AS sort_ts,
            src.name AS provider_id,
            sess.provider_session_id AS session_id,
            sess.source_path,
            COALESCE(
              NULLIF(sess.title, ''),
              NULLIF(proj.display_name, ''),
              proj.display_path
            ) AS session_title,
            proj.display_path AS project,
            sess.last_active_at,
            msg.content_text,
            msg.role,
            msg.ts,
            msg.seq,
            length(msg.content_text) AS content_len,
            snippet_config.snippet_probe AS snippet_probe,
            instr(
              CASE
                WHEN snippet_config.snippet_probe_is_ascii = 1 THEN lower(msg.content_text)
                ELSE msg.content_text
              END,
              CASE
                WHEN snippet_config.snippet_probe_is_ascii = 1 THEN snippet_config.snippet_probe_folded
                ELSE snippet_config.snippet_probe
              END
            ) AS snippet_pos
          FROM matched_messages matched
          JOIN messages_fts ON messages_fts.rowid = matched.message_id
          JOIN messages msg ON msg.id = matched.message_id
          JOIN sessions sess ON sess.id = msg.session_id
          JOIN projects proj ON proj.id = sess.project_id
          JOIN sources src ON src.id = sess.source_id
          CROSS JOIN snippet_config
          WHERE messages_fts MATCH ?
            AND {structured_clause}
          ORDER BY {ranked_order_by}
          LIMIT ?
        )
        SELECT
          message_id,
          score,
          sort_ts,
          provider_id,
          session_id,
          source_path,
          session_title,
          project,
          last_active_at,
          {snippet_source_sql} AS snippet_source,
          role,
          ts,
          seq
        FROM ranked_messages
        ORDER BY {final_order_by}
        "#
    );

    let mut params: Vec<rusqlite::types::Value> = vec![
        fts_query.clone().into(),
        i64::try_from(candidate_limit).unwrap_or(i64::MAX).into(),
        snippet_probe.into(),
        snippet_probe_folded.into(),
        snippet_probe_is_ascii.into(),
        fts_query.into(),
    ];
    params.extend(structured_params.iter().cloned());
    params.push(i64::try_from(limit).unwrap_or(i64::MAX).into());

    let mut stmt = connection
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare content search query: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            let snippet_source: String = row.get(9)?;
            Ok(InternalSearchHit {
                message_id: row.get(0)?,
                score: row.get(1)?,
                sort_ts: row.get(2)?,
                hit: SearchFragmentHit {
                    rank: 0,
                    provider_id: row.get(3)?,
                    session_id: row.get(4)?,
                    source_path: row.get(5)?,
                    session_title: row.get(6)?,
                    project: row.get(7)?,
                    last_active_at: row.get(8)?,
                    snippet: tokenizer::build_highlight_snippet(&snippet_source, query),
                    message_role: row.get(10)?,
                    message_timestamp: row.get(11)?,
                    seq: row.get(12)?,
                },
            })
        })
        .map_err(|e| format!("Failed to execute content search query: {e}"))?;

    let hits = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read content search results: {e}"))?;

    Ok(SearchContentResultInternal { total_count, hits })
}

fn search_content_substring(
    connection: &Connection,
    query: &str,
    limit: usize,
    provider_id: Option<&str>,
    since_ts: Option<i64>,
    project_path: Option<&str>,
) -> Result<SearchContentResultInternal, String> {
    let (snippet_probe, snippet_probe_folded, snippet_probe_is_ascii) =
        build_snippet_probe_params(query);
    let snippet_source_sql = build_snippet_source_sql();
    let (mut conditions, mut params): (Vec<String>, Vec<rusqlite::types::Value>) =
        build_structured_conditions(provider_id, since_ts, project_path);
    conditions.push("instr(msg.content_text, ?) > 0".to_string());
    params.push(query.to_string().into());

    let count_sql = format!(
        r#"
        SELECT COUNT(*)
        FROM messages msg
        JOIN sessions sess ON sess.id = msg.session_id
        JOIN projects proj ON proj.id = sess.project_id
        JOIN sources src ON src.id = sess.source_id
        WHERE {}
        "#,
        conditions.join(" AND ")
    );
    let total_count = connection
        .query_row(&count_sql, params_from_iter(params.iter()), |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|e| format!("Failed to count substring search results: {e}"))?;

    let sql = format!(
        r#"
        WITH snippet_config AS (
          SELECT
            ? AS snippet_probe,
            ? AS snippet_probe_folded,
            ? AS snippet_probe_is_ascii
        ),
        ranked_messages AS (
          SELECT
            msg.id AS message_id,
            1000000.0 AS score,
            COALESCE(msg.ts, sess.last_active_at, sess.created_at, 0) AS sort_ts,
            src.name AS provider_id,
            sess.provider_session_id AS session_id,
            sess.source_path,
            COALESCE(
              NULLIF(sess.title, ''),
              NULLIF(proj.display_name, ''),
              proj.display_path
            ) AS session_title,
            proj.display_path AS project,
            sess.last_active_at,
            msg.content_text,
            msg.role,
            msg.ts,
            msg.seq,
            length(msg.content_text) AS content_len,
            snippet_config.snippet_probe AS snippet_probe,
            instr(
              CASE
                WHEN snippet_config.snippet_probe_is_ascii = 1 THEN lower(msg.content_text)
                ELSE msg.content_text
              END,
              CASE
                WHEN snippet_config.snippet_probe_is_ascii = 1 THEN snippet_config.snippet_probe_folded
                ELSE snippet_config.snippet_probe
              END
            ) AS snippet_pos
          FROM messages msg
          JOIN sessions sess ON sess.id = msg.session_id
          JOIN projects proj ON proj.id = sess.project_id
          JOIN sources src ON src.id = sess.source_id
          CROSS JOIN snippet_config
          WHERE {}
          ORDER BY sort_ts DESC, msg.seq DESC
          LIMIT ?
        )
        SELECT
          message_id,
          score,
          sort_ts,
          provider_id,
          session_id,
          source_path,
          session_title,
          project,
          last_active_at,
          {snippet_source_sql} AS snippet_source,
          role,
          ts,
          seq
        FROM ranked_messages
        ORDER BY sort_ts DESC, seq DESC
        "#,
        conditions.join(" AND ")
    );

    let mut list_params: Vec<rusqlite::types::Value> = vec![
        snippet_probe.into(),
        snippet_probe_folded.into(),
        snippet_probe_is_ascii.into(),
    ];
    list_params.extend(params);
    list_params.push(i64::try_from(limit).unwrap_or(i64::MAX).into());

    let mut stmt = connection
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare substring search query: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(list_params.iter()), |row| {
            let snippet_source: String = row.get(9)?;
            Ok(InternalSearchHit {
                message_id: row.get(0)?,
                score: row.get(1)?,
                sort_ts: row.get(2)?,
                hit: SearchFragmentHit {
                    rank: 0,
                    provider_id: row.get(3)?,
                    session_id: row.get(4)?,
                    source_path: row.get(5)?,
                    session_title: row.get(6)?,
                    project: row.get(7)?,
                    last_active_at: row.get(8)?,
                    snippet: tokenizer::build_highlight_snippet(&snippet_source, query),
                    message_role: row.get(10)?,
                    message_timestamp: row.get(11)?,
                    seq: row.get(12)?,
                },
            })
        })
        .map_err(|e| format!("Failed to execute substring search query: {e}"))?;

    let hits = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read substring search results: {e}"))?;

    Ok(SearchContentResultInternal { total_count, hits })
}

fn build_structured_conditions(
    provider_id: Option<&str>,
    since_ts: Option<i64>,
    project_path: Option<&str>,
) -> (Vec<String>, Vec<rusqlite::types::Value>) {
    let mut conditions = vec!["COALESCE(msg.is_sidechain, 0) = 0".to_string()];
    let mut params: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(provider_id) = provider_id.filter(|value| !value.trim().is_empty()) {
        conditions.push("src.name = ?".to_string());
        params.push(provider_id.to_string().into());
    }

    if let Some(since_ts) = since_ts {
        conditions
            .push("COALESCE(msg.ts, sess.last_active_at, sess.created_at, 0) >= ?".to_string());
        params.push(since_ts.into());
    }

    if let Some(project_path) = project_path.filter(|value| !value.trim().is_empty()) {
        conditions.push("proj.display_path = ?".to_string());
        params.push(project_path.to_string().into());
    }

    (conditions, params)
}

fn merge_search_hits(
    fts_hits: Vec<InternalSearchHit>,
    fallback_hits: Vec<InternalSearchHit>,
    limit: usize,
    sort_by: Option<&str>,
) -> Vec<InternalSearchHit> {
    let mut seen = HashSet::new();
    let mut merged = Vec::new();

    if matches!(sort_by, Some("recent")) {
        for hit in fts_hits.into_iter().chain(fallback_hits) {
            if seen.insert(hit.message_id) {
                merged.push(hit);
            }
        }
        merged.sort_by(|left, right| {
            right
                .sort_ts
                .cmp(&left.sort_ts)
                .then_with(|| left.score.total_cmp(&right.score))
        });
    } else {
        for hit in fts_hits {
            if seen.insert(hit.message_id) {
                merged.push(hit);
            }
        }
        let mut fallback_only = Vec::new();
        for hit in fallback_hits {
            if seen.insert(hit.message_id) {
                fallback_only.push(hit);
            }
        }
        fallback_only.sort_by(|left, right| {
            right
                .sort_ts
                .cmp(&left.sort_ts)
                .then_with(|| left.score.total_cmp(&right.score))
        });
        merged.extend(fallback_only);
    }

    merged.truncate(limit);
    merged
}

fn finalize_search_result(total_count: i64, hits: Vec<InternalSearchHit>) -> SearchContentResult {
    let hits = hits
        .into_iter()
        .enumerate()
        .map(|(index, mut hit)| {
            hit.hit.rank = i64::try_from(index + 1).unwrap_or(i64::MAX);
            hit.hit
        })
        .collect::<Vec<_>>();
    SearchContentResult { total_count, hits }
}

#[derive(Debug, Clone)]
struct SearchContentResultInternal {
    total_count: i64,
    hits: Vec<InternalSearchHit>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search_index::schema;

    fn window_fixture() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        schema::run_migrations(&db).unwrap();
        db.execute_batch(
            r#"
            INSERT INTO sources(id, name, base_path) VALUES (1, 'codex', '/a'), (2, 'claude', '/b');
            INSERT INTO projects(id, source_id, slug, display_path, display_name)
              VALUES (1, 1, 'p', '/p', 'p'), (2, 2, 'q', '/q', 'q');
            INSERT INTO sessions(id, project_id, source_id, provider_session_id, source_path)
              VALUES (1, 1, 1, 'a', '/a'), (2, 2, 2, 'b', '/b');
            INSERT INTO messages(session_id, source_id, role, seq, is_sidechain) VALUES
              (1, 1, 'user', 0, 0), (1, 1, 'assistant', 2, 0), (1, 1, 'user', 3, 1),
              (1, 1, 'assistant', 8, 0), (1, 1, 'user', 9, 1), (1, 1, 'user', 23, 0),
              (1, 1, 'assistant', 45, 0), (1, 1, 'user', 46, 1), (2, 2, 'user', 4, 1);
            PRAGMA query_only = ON;
            "#,
        )
        .unwrap();
        db
    }

    fn assert_page(page: MessagePage, seqs: &[i64], earlier: bool, later: bool) {
        assert!(page.items.iter().map(|m| m.seq).eq(seqs.iter().copied()));
        assert_eq!((page.has_earlier, page.has_later), (earlier, later));
    }

    #[test]
    fn message_window_counts_visible_neighbors_across_gaps() {
        let db = window_fixture();
        let around = |seq, before, after| {
            let window = MessageWindow::Around { seq, before, after };
            get_message_window(&db, "codex", "/a", window).unwrap()
        };
        assert_page(around(8, 1, 1), &[2, 8, 23], true, true);
        assert_page(around(8, 2, 2), &[0, 2, 8, 23, 45], false, false);
        assert_page(around(0, 0, 0), &[0], false, true);
        assert_page(around(45, 0, 0), &[45], true, false);
        assert_page(around(23, 20, 20), &[0, 2, 8, 23, 45], false, false);
    }

    #[test]
    fn message_window_tail_orders_visible_rows_and_handles_empty_session() {
        let db = window_fixture();
        let tail = |n| get_message_window(&db, "codex", "/a", MessageWindow::Tail(n)).unwrap();
        assert_page(tail(1), &[45], true, false);
        assert_page(tail(3), &[8, 23, 45], true, false);
        assert_page(tail(5), &[0, 2, 8, 23, 45], false, false);
        let empty = get_message_window(&db, "claude", "/b", MessageWindow::Tail(50)).unwrap();
        assert_page(empty, &[], false, false);
    }

    #[test]
    fn message_window_requires_exact_session_and_visible_anchor() {
        let db = window_fixture();
        for (provider, path, seq) in [
            ("claude", "/a", 0),
            ("codex", "/b", 0),
            ("codex", "/a", 3),
            ("codex", "/a", 7),
            ("codex", "/a", i64::MAX),
        ] {
            let window = MessageWindow::Around {
                seq,
                before: 2,
                after: 2,
            };
            assert!(matches!(
                get_message_window(&db, provider, path, window),
                Err(SearchIndexError::NotFound(_))
            ));
        }
    }

    #[test]
    fn message_window_rejects_invalid_limits_before_arithmetic() {
        let db = window_fixture();
        for window in [
            MessageWindow::Tail(0),
            MessageWindow::Tail(51),
            MessageWindow::Around {
                seq: 0,
                before: 21,
                after: 0,
            },
            MessageWindow::Around {
                seq: 0,
                before: 0,
                after: usize::MAX,
            },
        ] {
            assert!(get_message_window(&db, "codex", "/a", window).is_err());
        }
    }

    #[test]
    fn list_projects_merges_same_path_across_sources() {
        let connection = Connection::open_in_memory().expect("in-memory db");
        schema::run_migrations(&connection).expect("schema");
        connection
            .execute_batch(
                r#"
                INSERT INTO sources(id, name, base_path) VALUES
                  (1, 'claude', '/tmp/claude'),
                  (2, 'codex', '/tmp/codex');
                INSERT INTO projects(id, source_id, slug, display_path, display_name) VALUES
                  (1, 1, 'app', '/work/app', 'app'),
                  (2, 2, 'app', '/work/app', 'app');
                INSERT INTO sessions(project_id, source_id, provider_session_id, source_path, message_count) VALUES
                  (1, 1, 'claude-1', '/tmp/claude/a.jsonl', 2),
                  (2, 2, 'codex-1', '/tmp/codex/a.jsonl', 3);
                "#,
            )
            .expect("fixture rows");

        let projects = list_projects(&connection, None).expect("projects");
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].project, "/work/app");
        assert_eq!(projects[0].project_name, "app");
        assert_eq!(projects[0].sessions_count, 2);
    }

    #[test]
    fn paged_sessions_use_stable_unique_tie_breaker() {
        let connection = Connection::open_in_memory().expect("in-memory db");
        schema::run_migrations(&connection).expect("schema");
        connection
            .execute_batch(
                r#"
                INSERT INTO sources(id, name, base_path) VALUES (1, 'claude', '/tmp/claude');
                INSERT INTO projects(id, source_id, slug, display_path, display_name)
                  VALUES (1, 1, 'app', '/work/app', 'app');
                INSERT INTO sessions(project_id, source_id, provider_session_id, source_path, last_active_at, created_at, message_count)
                  VALUES
                  (1, 1, 'a', '/tmp/claude/a.jsonl', 1000, 900, 1),
                  (1, 1, 'b', '/tmp/claude/b.jsonl', 1000, 900, 1),
                  (1, 1, 'c', '/tmp/claude/c.jsonl', 1000, 900, 0);
                "#,
            )
            .expect("fixture rows");

        let first = list_sessions_page(&connection, 1, 0, Some("claude"), Some("/work/app"))
            .expect("first page");
        let second = list_sessions_page(&connection, 1, 1, Some("claude"), Some("/work/app"))
            .expect("second page");
        assert_eq!(first.total_count, 2);
        assert_eq!(first.items.len(), 1);
        assert_eq!(second.items.len(), 1);
        assert_ne!(first.items[0].session_id, second.items[0].session_id);
        assert!(first.items[0].message_count > 0);
        assert!(second.items[0].message_count > 0);
    }

    #[test]
    fn startup_snapshot_keeps_preferred_source_and_provider_priority() {
        let connection = Connection::open_in_memory().expect("in-memory db");
        schema::run_migrations(&connection).expect("schema");
        connection
            .execute_batch(
                r#"
                INSERT INTO sources(id, name, base_path) VALUES
                  (1, 'omp', '/tmp/omp'),
                  (2, 'claude', '/tmp/claude');
                INSERT INTO projects(id, source_id, slug, display_path, display_name) VALUES
                  (1, 1, 'omp', '/work/omp', 'omp'),
                  (2, 2, 'claude', '/work/claude', 'claude');
                INSERT INTO sessions(project_id, source_id, provider_session_id, source_path, last_active_at, message_count) VALUES
                  (1, 1, 'omp-1', '/tmp/omp/one.jsonl', 100, 4),
                  (2, 2, 'claude-1', '/tmp/claude/one.jsonl', 50, 2),
                  (2, 2, 'claude-empty', '/tmp/claude/empty.jsonl', 40, 0);
                "#,
            )
            .expect("fixture rows");

        let default = startup_snapshot(&connection, None).expect("default snapshot");
        assert_eq!(default.source_id.as_deref(), Some("claude"));
        assert_eq!(default.source_ids, vec!["claude", "omp"]);
        assert_eq!(default.sessions.len(), 1);
        assert_eq!(default.sessions[0].session_id, "claude-1");

        let preferred = startup_snapshot(&connection, Some("omp")).expect("preferred snapshot");
        assert_eq!(preferred.source_id.as_deref(), Some("omp"));
        assert_eq!(preferred.sessions.len(), 1);
        assert_eq!(preferred.sessions[0].session_id, "omp-1");
        assert_eq!(preferred.projects.len(), 1);
        assert_eq!(preferred.projects[0].sessions_count, 1);
    }

    #[test]
    fn startup_schema_check_detects_missing_tables() {
        let empty = Connection::open_in_memory().expect("in-memory db");
        assert!(!schema::is_startup_schema_readable(&empty).expect("check empty"));
        schema::run_migrations(&empty).expect("schema");
        assert!(schema::is_startup_schema_readable(&empty).expect("check migrated"));
    }
}
