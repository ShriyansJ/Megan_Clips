//! Game artwork that Steam already keeps on this PC. Nothing is downloaded: if Steam has no art
//! for a game, the game keeps using a frame from its clips.
use crate::games::Game;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Steam app ids for the games MEGAN knows, which may be owned without being installed.
const KNOWN: &[(&str, &[u32])] = &[("cs2", &[730]), ("gtav", &[3240220, 271590])];

/// How long the list of installed Steam games is trusted before it's read again.
const FRESH: Duration = Duration::from_secs(300);

/// Wide artwork and the game's logo, copied into MEGAN's own artwork folder.
#[derive(Clone, Default)]
pub struct Art {
    pub wide: Option<PathBuf>,
    pub logo: Option<PathBuf>,
}

fn steam_dir() -> Option<PathBuf> {
    let found = windows_registry::CURRENT_USER.open(r"Software\Valve\Steam").and_then(|k| k.get_string("SteamPath")).ok().map(PathBuf::from);
    found.or_else(|| Some(PathBuf::from(r"C:\Program Files (x86)\Steam"))).filter(|p| p.join("steamapps").is_dir())
}

/// The quoted values after `key` in a Valve text file, in order.
fn values<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let quoted = format!("\"{key}\"");
    text.lines()
        .filter_map(|l| l.trim().strip_prefix(&quoted))
        .filter_map(|rest| rest.trim().strip_prefix('"')?.strip_suffix('"'))
        .collect()
}

/// Every installed Steam game: app id and name.
fn installed(steam: &Path) -> Vec<(u32, String)> {
    let mut libraries = vec![steam.to_path_buf()];
    if let Ok(text) = std::fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf")) {
        libraries.extend(values(&text, "path").into_iter().map(|p| PathBuf::from(p.replace(r"\\", r"\"))));
    }
    libraries.sort();
    libraries.dedup();
    let mut apps = vec![];
    for lib in libraries {
        let Ok(dir) = std::fs::read_dir(lib.join("steamapps")) else { continue };
        for entry in dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            if let (Some(id), Some(title)) = (values(&text, "appid").first().and_then(|v| v.parse().ok()), values(&text, "name").first()) {
                apps.push((id, title.to_string()));
            }
        }
    }
    apps
}

/// Letters and digits only, lower case, so "MECCHA CHAMELEON" matches "Meccha Chameleon".
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A file Steam cached for this app. Newer Steam keeps them in a folder per app, sometimes one level deeper.
fn cached(steam: &Path, app: u32, file: &str) -> Option<PathBuf> {
    let cache = steam.join(r"appcache\librarycache");
    let (stem, ext) = file.rsplit_once('.')?;
    let flat = cache.join(format!("{app}_{stem}.{ext}"));
    let own = cache.join(app.to_string());
    [own.join(file), flat].into_iter().find(|p| p.is_file()).or_else(|| {
        std::fs::read_dir(&own).ok()?.flatten().map(|e| e.path().join(file)).find(|p| p.is_file())
    })
}

/// Copies Steam's file into MEGAN's artwork folder, unless the same file is already there.
fn keep(src: PathBuf, artwork: &Path, name: String) -> Option<PathBuf> {
    let dest = artwork.join(name);
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if size(&dest) != size(&src) {
        std::fs::create_dir_all(artwork).ok()?;
        std::fs::copy(&src, &dest).ok()?;
    }
    Some(dest)
}

fn art_for(steam: &Path, artwork: &Path, app: u32) -> Art {
    let wide = cached(steam, app, "library_hero.jpg").or_else(|| cached(steam, app, "header.jpg"));
    let logo = cached(steam, app, "logo.png");
    Art {
        wide: wide.and_then(|p| keep(p, artwork, format!("steam-{app}-wide.jpg"))),
        logo: logo.and_then(|p| keep(p, artwork, format!("steam-{app}-logo.png"))),
    }
}

/// Artwork for each game that Steam has some for, by game id.
pub fn art(artwork: &Path, games: &[Game]) -> HashMap<i64, Art> {
    static INSTALLED: Mutex<Option<(Instant, Vec<(u32, String)>)>> = Mutex::new(None);
    let Some(steam) = steam_dir() else { return HashMap::new() };
    let apps = {
        let mut list = INSTALLED.lock().unwrap_or_else(|p| p.into_inner());
        if list.as_ref().is_none_or(|(at, _)| at.elapsed() > FRESH) {
            *list = Some((Instant::now(), installed(&steam)));
        }
        list.as_ref().map(|(_, apps)| apps.clone()).unwrap_or_default()
    };
    let mut found = HashMap::new();
    for game in games {
        let names: Vec<String> = std::iter::once(plain(&game.name)).chain(game.aliases.iter().map(|a| plain(a))).filter(|n| !n.is_empty()).collect();
        let mut ids: Vec<u32> = KNOWN.iter().filter(|(slug, _)| *slug == game.slug).flat_map(|(_, ids)| ids.iter().copied()).collect();
        ids.extend(apps.iter().filter(|(_, title)| names.contains(&plain(title))).map(|(id, _)| *id));
        if let Some(art) = ids.into_iter().map(|id| art_for(&steam, artwork, id)).find(|a| a.wide.is_some()) {
            found.insert(game.id, art);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_valve_text_files() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(values(vdf, "path"), [r"C:\\Program Files (x86)\\Steam", r"D:\\SteamLibrary"]);
        assert_eq!(plain("MECCHA CHAMELEON"), plain("Meccha Chameleon"));
        assert_eq!(plain("Counter-Strike 2"), "counterstrike2");
    }
}
