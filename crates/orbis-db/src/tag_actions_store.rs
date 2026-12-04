use crate::{OrbisStore, Result};
use orbis_types::{ActionGroup, builtin_action_groups};
use rusqlite::{Connection, params};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn ensure_action_groups_table(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tag_action_groups (\
            id TEXT PRIMARY KEY, \
            name TEXT NOT NULL, \
            actions_json TEXT NOT NULL, \
            updated_at INTEGER NOT NULL\
         );",
    )?;
    Ok(())
}

impl OrbisStore {
    pub fn list_tag_action_groups(&self) -> Result<Vec<ActionGroup>> {
        let mut groups = builtin_action_groups();
        let has_table: bool = self
            .conn
            .query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='tag_action_groups')", [], |r| r.get(0))
            .unwrap_or(false);
        if !has_table {
            return Ok(groups);
        }
        let mut stmt = self.conn.prepare("SELECT id, name, actions_json FROM tag_action_groups ORDER BY name ASC")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        for row in rows.flatten() {
            if let Ok(actions) = serde_json::from_str(&row.2) {
                groups.push(ActionGroup { id: row.0, name: row.1, actions, builtin: false });
            }
        }
        Ok(groups)
    }
}

pub(crate) fn exec_save_action_group(conn: &Connection, group: &ActionGroup) -> Result<bool> {
    if group.builtin || group.id.trim().is_empty() || group.name.trim().is_empty() {
        return Ok(false);
    }
    ensure_action_groups_table(conn)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let json = serde_json::to_string(&group.actions)?;
    conn.execute(
        "INSERT OR REPLACE INTO tag_action_groups (id, name, actions_json, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![group.id.trim(), group.name.trim(), json, now],
    )?;
    Ok(true)
}

pub(crate) fn exec_delete_action_group(conn: &Connection, id: &str) -> Result<bool> {
    ensure_action_groups_table(conn)?;
    let changed = conn.execute("DELETE FROM tag_action_groups WHERE id = ?1", params![id.trim()])?;
    Ok(changed > 0)
}
