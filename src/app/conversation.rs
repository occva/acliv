use super::can_delete_session;
use acliv_core::search_index::{self, IndexedMessage, IndexedSession};
use acliv_core::session_manager::{self, SessionMessage, SessionMeta};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionTarget {
    pub(super) provider_id: String,
    pub(super) session_id: String,
    pub(super) source_path: String,
}

impl SessionTarget {
    pub(super) fn new(session: &IndexedSession) -> Self {
        Self {
            provider_id: session.provider_id.clone(),
            session_id: session.session_id.clone(),
            source_path: session.source_path.clone(),
        }
    }

    pub(crate) fn provider_id(&self) -> &str {
        &self.provider_id
    }

    pub(crate) fn display_id(&self) -> std::borrow::Cow<'_, str> {
        super::display_session_id(&self.provider_id, &self.session_id, &self.source_path)
    }

    pub(super) fn matches(&self, session: &IndexedSession) -> bool {
        session.provider_id == self.provider_id
            && session.session_id == self.session_id
            && session.source_path == self.source_path
    }

    pub(super) fn can_delete(&self, session: &IndexedSession, index_only: bool) -> bool {
        self.matches(session) && session.source_missing == index_only && can_delete_session(session)
    }

    pub(super) fn delete(&self, index_only: bool) -> Result<bool, String> {
        if index_only {
            return search_index::delete_source_missing_indexed_session(
                &self.provider_id,
                &self.source_path,
            );
        }
        let deleted = session_manager::delete_session(
            &self.provider_id,
            &self.session_id,
            &self.source_path,
        )?;
        if deleted {
            search_index::delete_indexed_session(&self.provider_id, &self.source_path)?;
        }
        Ok(deleted)
    }
}

// Only the first import lacks index rows. Keep provider metadata intact until
// the first snapshot, then use the snapshot directly, including missing sources.
pub(super) fn scanned_session(meta: SessionMeta) -> Option<IndexedSession> {
    Some(IndexedSession {
        provider_id: meta.provider_id,
        session_id: meta.session_id,
        source_path: meta.source_path?,
        title: meta.title,
        summary: meta.summary,
        resume_command: meta.resume_command,
        project: meta
            .project_dir
            .or_else(|| meta.cwd.clone())
            .unwrap_or_default(),
        project_name: String::new(),
        cwd: meta.cwd,
        model: meta.model,
        created_at: meta.created_at,
        last_active_at: meta.last_active_at,
        message_count: 0,
        has_tool_use: false,
        archived: meta.archived,
        tokens_used: meta.tokens_used,
        source_missing: false,
    })
}

pub(super) struct Transcript {
    pub messages: Vec<SessionMessage>,
    pub jump: Option<usize>,
    pub mermaid: Vec<String>,
}

impl Transcript {
    pub(super) fn load(provider: &str, path: &str, seq: Option<usize>) -> Result<Self, String> {
        match search_index::get_indexed_session_messages(provider, path) {
            Ok(rows) => Ok(Self::from_index(rows, seq)),
            Err(_) => session_manager::load_messages(provider, path)
                .map(|rows| Self::from_source(rows, seq)),
        }
    }

    fn from_index(rows: Vec<IndexedMessage>, seq: Option<usize>) -> Self {
        // The index omits sidechains but keeps the original, non-contiguous seq.
        let jump = seq.and_then(|seq| rows.binary_search_by_key(&(seq as i64), |row| row.seq).ok());
        let messages = rows
            .into_iter()
            .map(|row| SessionMessage {
                msg_uuid: row.msg_uuid,
                parent_uuid: row.parent_uuid,
                role: row.role,
                kind: row.kind,
                name: row.name,
                call_id: row.call_id,
                content: row.content,
                ts: row.ts,
                is_sidechain: row.is_sidechain,
                tool_names: row.tool_names,
                model: row.model,
                is_error: row.is_error,
                truncated: row.truncated,
            })
            .collect();
        Self::new(messages, jump)
    }

    fn from_source(mut messages: Vec<SessionMessage>, seq: Option<usize>) -> Self {
        let jump = seq
            .filter(|&i| messages.get(i).is_some_and(|m| !m.is_sidechain))
            .map(|i| messages[..i].iter().filter(|m| !m.is_sidechain).count());
        messages.retain(|message| !message.is_sidechain);
        Self::new(messages, jump)
    }

    fn new(messages: Vec<SessionMessage>, jump: Option<usize>) -> Self {
        let mermaid = crate::ui::mermaid_sources_in_messages(&messages);
        Self {
            messages,
            jump,
            mermaid,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{affects_detail, cleanup_project_keys, SearchEntry};
    use acliv_core::search_index::types::IndexedSourceRef;
    use std::collections::{HashMap, HashSet};

    fn session(id: &str) -> IndexedSession {
        IndexedSession {
            provider_id: "codex".into(),
            session_id: id.into(),
            source_path: format!("/{id}.jsonl"),
            title: None,
            summary: None,
            resume_command: Some(format!("codex resume {id}")),
            project: "/work".into(),
            project_name: "work".into(),
            cwd: None,
            model: None,
            created_at: None,
            last_active_at: None,
            message_count: 1,
            has_tool_use: false,
            archived: false,
            tokens_used: None,
            source_missing: false,
        }
    }

    #[test]
    fn display_ids_keep_distinct_suffixes_and_decode_hermes_profiles_once() {
        use crate::app::display_session_id;
        for id in [
            "12345678-aaaa-4000-8000-000000000001",
            "12345678-aaaa-4000-8000-000000000002",
        ] {
            assert_eq!(display_session_id("codex", id, "/test.jsonl"), id);
        }
        assert_eq!(
            display_session_id("hermes", "work#id%23%2523", "/a#b/state.db#id%23%2523"),
            "id#%23"
        );
    }

    #[test]
    fn delete_confirmation_survives_reordering_but_rejects_replacements() {
        let mut rows = [session("a"), session("b")];
        let target = SessionTarget::new(&rows[0]);
        rows.swap(0, 1);
        assert!(!target.can_delete(&rows[0], false));
        assert!(target.can_delete(&rows[1], false));
        rows[1].source_missing = true;
        assert!(!target.can_delete(&rows[1], false));
        assert!(target.can_delete(&rows[1], true));
        rows[1].source_path = "/archive/a.jsonl".into();
        assert!(!target.can_delete(&rows[1], true));
    }

    #[test]
    fn watcher_only_replaces_detail_for_matching_source() {
        let mut current = session("a");
        current.provider_id = "opencode".into();
        current.source_path = "/store/db#a".into();
        let mut change = IndexedSourceRef {
            provider_id: "opencode".into(),
            source_path: "/store/db#a".into(),
        };
        assert!(affects_detail(&current, std::slice::from_ref(&change)));
        change.source_path = "/store/db#b".into();
        assert!(!affects_detail(&current, &[change]));
        assert!(affects_detail(&current, &[]));
        assert!(!can_delete_session(&current));
    }

    #[test]
    fn search_opens_complete_session_only_for_matching_source() {
        let entry = SearchEntry {
            provider_id: "codex".into(),
            session_id: "a".into(),
            source_path: "/a.jsonl".into(),
            title: "a".into(),
            project: "/work".into(),
            timestamp: None,
            snippet: None,
            seq: Some(3),
        };
        let mut rows = [session("a"), session("a")];
        rows[0].provider_id = "claude".into();
        assert_eq!(entry.position(&rows[..1]), None);
        let row = &rows[entry.position(&rows).unwrap()];
        assert_eq!(row.provider_id, "codex");
        assert_eq!(row.resume_command.as_deref(), Some("codex resume a"));
        rows[1].source_path = "/moved/a.jsonl".into();
        assert_eq!(entry.position(&rows), None);
    }

    #[test]
    fn search_jump_uses_original_sequence_and_skips_sidechains() {
        let indexed = |seq| IndexedMessage {
            seq,
            msg_uuid: None,
            parent_uuid: None,
            role: "user".into(),
            kind: "message".into(),
            name: None,
            call_id: None,
            content: format!("line {seq}"),
            ts: None,
            is_sidechain: false,
            tool_names: vec![],
            model: None,
            is_error: false,
            truncated: false,
        };
        let from_index = Transcript::from_index(vec![indexed(0), indexed(2), indexed(3)], Some(2));
        let mut raw: Vec<_> = (0..4)
            .map(|i| SessionMessage::plain("user".into(), format!("line {i}"), None))
            .collect();
        raw[1].is_sidechain = true;
        let from_source = Transcript::from_source(raw, Some(2));
        for detail in [from_index, from_source] {
            assert_eq!(detail.messages[detail.jump.unwrap()].content, "line 2");
            assert_eq!(detail.messages.len(), 3);
        }
        assert_eq!(
            Transcript::from_index(vec![indexed(0), indexed(2)], Some(1)).jump,
            None
        );
        assert_eq!(Transcript::from_index(vec![indexed(0)], None).jump, None);
    }

    #[test]
    fn cleanup_projects_follow_provider_scope_without_widening_selection() {
        let options = HashMap::from([
            (
                "omp".into(),
                HashSet::from(["/shared".into(), "/omp".into()]),
            ),
            (
                "codex".into(),
                HashSet::from(["/shared".into(), "/codex".into()]),
            ),
        ]);
        let all = HashSet::new();
        let codex = HashSet::from(["codex".into()]);
        assert_eq!(
            cleanup_project_keys(&options, &all, &all),
            ["/codex", "/omp", "/shared"]
        );
        assert_eq!(
            cleanup_project_keys(&options, &codex, &all),
            ["/codex", "/shared"]
        );
        let selected = HashSet::from(["/omp".into()]);
        assert!(cleanup_project_keys(&options, &codex, &selected).contains(&"/omp".to_owned()));
    }
}
