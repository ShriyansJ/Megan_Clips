//! What's new: after MEGAN updates, the notes of every version since the one you last opened.
//!
//! The notes are CHANGELOG.md, built into the app, so they show without the internet and match the version you have.
use crate::state::Core;
use anyhow::Result;
use serde::Serialize;

const CHANGELOG: &str = include_str!("../../CHANGELOG.md");
/// The newest version whose notes you've seen.
const KEY: &str = "seen_version";

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    pub version: String,
    /// YYYY-MM-DD.
    pub date: Option<String>,
    /// Markdown: paragraphs, "- " lists and **bold**.
    pub notes: String,
}

fn number(v: &str) -> Option<(u32, u32, u32)> {
    let mut parts = v.trim().trim_start_matches('v').splitn(3, '.').map(|p| p.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// Each "## 1.2.15 · 2026-12-15" heading and what's under it, as written.
fn parse(text: &str) -> Vec<Notes> {
    let mut all: Vec<Notes> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let mut bits = head.split('·').map(str::trim);
            if let Some(version) = bits.next().filter(|v| number(v).is_some()) {
                let date = bits.next().filter(|d| !d.is_empty()).map(str::to_owned);
                all.push(Notes { version: version.to_owned(), date, notes: String::new() });
                continue;
            }
        }
        if let Some(last) = all.last_mut() {
            last.notes.push_str(line);
            last.notes.push('\n');
        }
    }
    for n in &mut all {
        n.notes = n.notes.trim().to_owned();
    }
    all
}

/// Newest first: the versions after `seen`, up to and including `current`. Without `seen`, just `current`'s.
fn between(all: Vec<Notes>, seen: Option<&str>, current: &str) -> Vec<Notes> {
    let Some(now) = number(current) else { return Vec::new() };
    let after = seen.and_then(number);
    let mut picked: Vec<Notes> = all
        .into_iter()
        .filter(|n| number(&n.version).is_some_and(|v| v <= now && after.map_or(v == now, |a| v > a)))
        .collect();
    picked.sort_by_key(|n| std::cmp::Reverse(number(&n.version)));
    picked
}

fn current(core: &Core) -> String {
    core.app.package_info().version.to_string()
}

fn seen(core: &Core) -> Option<String> {
    core.db.lock().query_row("SELECT value FROM settings WHERE key=?1", [KEY], |r| r.get(0)).ok()
}

/// As MEGAN opens. A library that's brand new has nothing to catch up on, so it starts as seen.
pub fn start(core: &Core) {
    if seen(core).is_some() {
        return;
    }
    let fresh = {
        let db = core.db.lock();
        let has = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0;
        !has("SELECT COUNT(*) FROM settings WHERE key='app'") && !has("SELECT COUNT(*) FROM folders")
    };
    if fresh {
        let _ = mark_seen(core);
    }
}

/// What's changed since you last looked, newest first. Empty when there's nothing new.
pub fn unseen(core: &Core) -> Vec<Notes> {
    let now = current(core);
    let seen = seen(core);
    if seen.as_deref().and_then(number) >= number(&now) {
        return Vec::new();
    }
    between(parse(CHANGELOG), seen.as_deref(), &now)
}

/// Every version up to this one, newest first.
pub fn all(core: &Core) -> Vec<Notes> {
    between(parse(CHANGELOG), Some("0.0.0"), &current(core))
}

pub fn mark_seen(core: &Core) -> Result<()> {
    core.db.lock().execute(
        "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [KEY, &current(core)],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# What's new\n\nIntro.\n\n## 1.2.15 · 2026-12-15\n\nPost to channels.\n\n- One\n- Two\n\n## 1.2.14 · 2026-12-15\n\nNew photo.\n\n**What's new**\n\nMore.\n\n## 1.2.9\n\nVoice.\n\n## 1.1.10 · 2026-12-01\n\nTen.\n";

    fn versions(n: &[Notes]) -> Vec<&str> {
        n.iter().map(|n| n.version.as_str()).collect()
    }

    #[test]
    fn the_changelog_is_read_version_by_version() {
        let all = parse(TEXT);
        assert_eq!(versions(&all), ["1.2.15", "1.2.14", "1.2.9", "1.1.10"]);
        assert_eq!(all[0], Notes { version: "1.2.15".into(), date: Some("2026-12-15".into()), notes: "Post to channels.\n\n- One\n- Two".into() });
        assert_eq!(all[1].notes, "New photo.\n\n**What's new**\n\nMore."); // a heading inside the notes isn't a version
        assert_eq!(all[2].date, None);
    }

    #[test]
    fn every_version_skipped_is_shown_newest_first() {
        assert_eq!(versions(&between(parse(TEXT), Some("1.2.9"), "1.2.15")), ["1.2.15", "1.2.14"]);
        // Versions compare as numbers: 1.1.10 is newer than 1.1.9.
        assert_eq!(versions(&between(parse(TEXT), Some("1.1.9"), "1.2.9")), ["1.2.9", "1.1.10"]);
        assert_eq!(versions(&between(parse(TEXT), Some("1.2.14"), "1.2.14")), Vec::<&str>::new());
        // Without a version seen (a library from before this was added), only the one you have now.
        assert_eq!(versions(&between(parse(TEXT), None, "1.2.15")), ["1.2.15"]);
        assert_eq!(versions(&between(parse(TEXT), Some("0.0.0"), "1.2.14")), ["1.2.14", "1.2.9", "1.1.10"]);
    }

    #[test]
    fn the_real_changelog_has_notes_for_this_version() {
        let all = parse(CHANGELOG);
        let here = env!("CARGO_PKG_VERSION");
        let this = all.iter().find(|n| n.version == here).unwrap_or_else(|| panic!("CHANGELOG.md has no notes for {here}"));
        assert!(!this.notes.is_empty());
        let mut sorted = versions(&all).into_iter().filter_map(number).collect::<Vec<_>>();
        sorted.sort_by(|a, b| b.cmp(a));
        assert_eq!(sorted, versions(&all).into_iter().filter_map(number).collect::<Vec<_>>(), "newest first");
    }
}
