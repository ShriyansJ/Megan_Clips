//! Game categories and the evidence that identifies them.
use crate::db::now_ms;
use anyhow::Result;
use rusqlite::{params, Connection, Row};
use serde::Serialize;

pub const OTHER: &str = "other";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub colour: String,
    pub enabled: bool,
    pub aliases: Vec<String>,
    pub prompts: Vec<String>,
    pub cover_path: Option<String>,
    /// Wide artwork and logo from Steam, when it has some for this game. See `steam`.
    pub art_path: Option<String>,
    pub logo_path: Option<String>,
}

struct Builtin {
    slug: &'static str,
    name: &'static str,
    colour: &'static str,
    aliases: &'static [&'static str],
    prompts: &'static [&'static str],
    /// On-screen text that practically only appears in this game.
    strong: &'static [&'static str],
    /// Suggestive text that needs company.
    weak: &'static [&'static str],
}

const BUILTIN: &[Builtin] = &[
    Builtin {
        slug: "valorant", name: "Valorant", colour: "#ff5c6c", aliases: &["valorant"],
        prompts: &[
            "a screenshot of Valorant gameplay",
            "a Valorant first-person shooter match with agent abilities and the minimap in the top left",
            "the Valorant HUD with health, shield, abilities and ammo at the bottom",
            "the Valorant agent select screen or buy menu",
            "a Valorant kill banner after eliminating an enemy",
        ],
        strong: &["valorant", "spike planted", "plant the spike", "defuse the spike", "spike carrier", "combat report", "buy phase", "press b to buy"],
        weak: &["vandal", "phantom", "sheriff", "spectre", "guardian", "bulldog", "marshal", "outlaw", "jett", "reyna", "raze", "omen", "killjoy", "cypher",
            "chamber", "clove", "neon", "sova", "skye", "viper", "brimstone", "a site", "b site", "a main", "b main", "thrifty", "ace", "clutch", "spike", "radianite"],
    },
    Builtin {
        slug: "minecraft", name: "Minecraft", colour: "#6fbf5a", aliases: &["minecraft", "lunar client", "badlion client", "all the mods", "feather client"],
        prompts: &[
            "a screenshot of Minecraft gameplay",
            "a blocky voxel world in Minecraft with a hotbar, hearts and hunger bar",
            "a Minecraft inventory or crafting screen",
            "Minecraft player versus player combat on a multiplayer server",
            "a modded Minecraft world",
        ],
        strong: &["minecraft", "hypixel", "lunar client", "bed wars", "bedwars", "skywars", "advancement made", "creeper"],
        weak: &["crafting", "inventory", "netherite", "diamond sword", "enchant", "nether", "xyz", "cps"],
    },
    Builtin {
        slug: "roblox", name: "Roblox", colour: "#41c9c0", aliases: &["roblox"],
        prompts: &[
            "a screenshot of a Roblox game",
            "Roblox characters with blocky avatars",
            "a Roblox experience with the Roblox menu button in the top left",
            "a Roblox obby",
        ],
        strong: &["roblox", "robux"],
        weak: &["obby", "gamepass", "game pass", "rebirth"],
    },
    Builtin {
        slug: "cs2", name: "Counter-Strike 2", colour: "#f0a848", aliases: &["counter-strike 2", "counter-strike", "counter strike", "cs2", "csgo"],
        prompts: &[
            "a screenshot of Counter-Strike 2 gameplay",
            "Counter-Strike first-person view holding an AK-47 or a knife on Dust 2",
            "the Counter-Strike HUD with radar, money and kill feed",
        ],
        strong: &["counter-strike", "counter-terrorists", "terrorists win", "bomb has been planted", "dust ii", "you have the bomb", "deathmatch warmup"],
        weak: &["inferno", "mirage", "nuke", "ancient", "anubis", "overpass", "ak-47", "m4a1-s", "m4a4", "awp", "desert eagle", "usp-s", "glock-18"],
    },
    Builtin {
        slug: "fortnite", name: "Fortnite", colour: "#5aa9ff", aliases: &["fortnite"],
        prompts: &[
            "a screenshot of Fortnite gameplay",
            "Fortnite battle royale third-person view of a cartoon character with building and shield bar",
            "the Fortnite lobby or item shop",
            "a Fortnite victory royale screen",
        ],
        strong: &["fortnite", "victory royale", "v-bucks", "battle bus", "storm eye", "supply drop"],
        weak: &["knocked", "item shop", "shield potion", "zero build", "storm surge", "reboot van"],
    },
    Builtin {
        slug: "gtav", name: "Grand Theft Auto V", colour: "#7fd08a", aliases: &["grand theft auto", "gta v", "gta5", "gta 5", "gtav", "fivem"],
        prompts: &[
            "a screenshot of Grand Theft Auto V gameplay",
            "GTA 5 driving a car in Los Santos with the circular minimap in the bottom left",
            "a GTA Online third-person character in Los Santos",
        ],
        strong: &["grand theft auto", "los santos", "gta online", "rockstar games", "blaine county", "vinewood"],
        weak: &["wasted", "busted", "mission passed", "heist", "lspd"],
    },
    Builtin {
        slug: OTHER, name: "Other", colour: "#a6a1b2", aliases: &[],
        prompts: &[
            "a screenshot of Elden Ring", "a golf video game", "a horror video game in dark corridors", "a racing video game",
            "a screenshot of Discord", "a desktop with a web browser", "a person on a webcam", "a mountain climbing co-op video game",
            "a factory building video game", "a 2D stick figure fighting game", "a screenshot of Marvel Rivals", "a screenshot of Among Us",
            "a cooking video game", "a screenshot of an indie co-op video game", "a screenshot of an anime video game",
            "a screenshot of Overwatch", "a screenshot of Call of Duty", "a screenshot of League of Legends",
            "a screenshot of Rocket League", "a black screen",
        ],
        strong: &[],
        weak: &[],
    },
];

/// On-screen text weights for a game: (phrase, log-evidence).
pub fn ocr_terms(game: &Game) -> Vec<(String, f32)> {
    let mut terms: Vec<(String, f32)> = game.aliases.iter().map(|a| (a.to_lowercase(), 2.0)).collect();
    if let Some(b) = BUILTIN.iter().find(|b| b.slug == game.slug) {
        terms.extend(b.strong.iter().map(|t| (t.to_string(), 1.6)));
        terms.extend(b.weak.iter().map(|t| (t.to_string(), 0.4)));
    }
    terms.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    terms.dedup_by(|a, b| a.0 == b.0);
    terms
}

pub fn seed_builtin(conn: &Connection) -> Result<()> {
    for (i, b) in BUILTIN.iter().enumerate() {
        let sort = if b.slug == OTHER { 1000 } else { i as i64 };
        conn.execute(
            "INSERT INTO games(slug,name,kind,colour,aliases,prompts,sort,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(slug) DO UPDATE SET prompts=excluded.prompts",
            params![
                b.slug, b.name, if b.slug == OTHER { "other" } else { "builtin" }, b.colour,
                serde_json::to_string(b.aliases)?, serde_json::to_string(b.prompts)?, sort, now_ms()
            ],
        )?;
    }
    Ok(())
}

fn row(r: &Row) -> rusqlite::Result<Game> {
    let json = |s: String| serde_json::from_str(&s).unwrap_or_default();
    Ok(Game {
        id: r.get(0)?,
        slug: r.get(1)?,
        name: r.get(2)?,
        kind: r.get(3)?,
        colour: r.get(4)?,
        enabled: r.get(5)?,
        aliases: json(r.get(6)?),
        prompts: json(r.get(7)?),
        cover_path: r.get(8)?,
        art_path: None,
        logo_path: None,
    })
}

pub fn all(conn: &Connection) -> Result<Vec<Game>> {
    let mut st = conn.prepare_cached(
        "SELECT id,slug,name,kind,colour,enabled,aliases,prompts,cover_path FROM games ORDER BY sort,name COLLATE NOCASE",
    )?;
    let rows = st.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn default_prompts(name: &str) -> Vec<String> {
    vec![
        format!("a screenshot of {name}"),
        format!("a screenshot of {name} gameplay"),
        format!("the video game {name}"),
    ]
}
