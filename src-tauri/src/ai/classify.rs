//! Fuses vision, on-screen text, file metadata and your corrections into one confidence score.
//!
//! Each source contributes log-evidence per game; the softmax of the sum is the confidence. Vision always
//! runs. Metadata on its own is capped so it cannot reach the automatic threshold without vision agreeing.
use super::clip::dot;
use crate::games::{self, Game, OTHER};
use serde::Serialize;
use std::path::Path;

const LOGIT_SCALE: f32 = 100.0; // OpenCLIP's trained temperature
const VISION_FLOOR: f32 = 0.01;
const OCR_CAP: f32 = 3.5;
const META_TITLE: f32 = 3.0;
/// The same recorded window as a clip you sorted by hand. Outweighs a visual guess, since a game you added has
/// no tuned prompts, but not by enough to skip review when the picture clearly says otherwise.
const META_LEARNED: f32 = 6.0;
const META_FILENAME: f32 = 2.6;
const META_FOLDER: f32 = 1.8;
/// Below this similarity, two clips of the same game and of different games look alike (measured).
const EXEMPLAR_FROM: f32 = 0.85;
const EXEMPLAR_FULL: f32 = 0.94;
const EXEMPLAR_WEIGHT: f32 = 4.5;

pub struct GameModel {
    pub game: Game,
    pub prompts: Vec<Vec<f32>>,
    pub terms: Vec<(String, f32)>,
    pub exemplars: Vec<Exemplar>,
}

/// A clip you assigned to this game by hand.
pub struct Exemplar {
    pub clip_id: i64,
    /// Mean of its frame embeddings.
    pub vector: Vec<f32>,
    /// Normalised title of the recorded window, when that names a game rather than a browser or chat app.
    pub window: Option<String>,
}

impl Exemplar {
    pub fn new(clip_id: i64, vector: Vec<f32>, window_title: Option<&str>) -> Self {
        let window = window_title.map(words).filter(|w| !w.trim().is_empty() && !DESKTOP_APPS.iter().any(|a| w.contains(a)));
        Exemplar { clip_id, vector, window }
    }
}

/// Windows that show anything at all, so their title says nothing about the game.
const DESKTOP_APPS: [&str; 8] = ["discord", "chrome", "firefox", "edge", "opera", "whatsapp", "explorer", "desktop"];

pub struct Observation<'a> {
    pub clip_id: i64,
    pub frames: &'a [Vec<f32>],
    pub ocr: &'a str,
    pub path: &'a Path,
    pub source_title: Option<&'a str>,
    /// The title was written by a recorder, so it names the window that was captured.
    pub title_is_window: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub game_id: i64,
    pub name: String,
    pub score: f32,
    pub vision: f32,
    pub text: f32,
    pub text_hits: Vec<String>,
    pub metadata: f32,
    pub metadata_hit: Option<String>,
    pub corrections: f32,
}

#[derive(Debug, Clone)]
pub struct Prediction {
    pub game_id: i64,
    pub confidence: f32,
    /// Highest score first.
    pub evidence: Vec<Evidence>,
}

pub fn mean_vector(frames: &[Vec<f32>]) -> Vec<f32> {
    let mut m = vec![0.0; frames.first().map_or(0, Vec::len)];
    for f in frames {
        m.iter_mut().zip(f).for_each(|(a, b)| *a += b);
    }
    super::clip::normalise(m)
}

fn softmax(v: &[f32]) -> Vec<f32> {
    let max = v.iter().copied().fold(f32::MIN, f32::max);
    let ex: Vec<f32> = v.iter().map(|x| (x - max).exp()).collect();
    let sum: f32 = ex.iter().sum();
    ex.into_iter().map(|x| x / sum).collect()
}

/// Lowercase, punctuation to spaces, padded so ` term ` matches whole words only.
fn words(s: &str) -> String {
    let mut out = String::from(" ");
    for c in s.chars() {
        let c = if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' };
        if c != ' ' || !out.ends_with(' ') {
            out.push(c);
        }
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}

fn mentions(haystack: &str, term: &str) -> bool {
    haystack.contains(&words(term))
}

pub fn classify(games: &[GameModel], obs: &Observation) -> Option<Prediction> {
    if games.is_empty() || obs.frames.is_empty() {
        return None;
    }
    // Vision: each frame votes with a probability per game, using its best-matching prompt.
    let mut vision = vec![0.0f32; games.len()];
    for f in obs.frames {
        let logits: Vec<f32> = games
            .iter()
            .map(|g| g.prompts.iter().map(|p| dot(f, p)).fold(-1.0, f32::max) * LOGIT_SCALE)
            .collect();
        vision.iter_mut().zip(softmax(&logits)).for_each(|(v, p)| *v += p / obs.frames.len() as f32);
    }

    let ocr = words(obs.ocr);
    let title = words(obs.source_title.unwrap_or(""));
    let stem = words(&obs.path.file_stem().unwrap_or_default().to_string_lossy());
    let folder = words(&obs.path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy());
    let mean = mean_vector(obs.frames);

    // Titles are learned from corrections only when no game claims the title by name, so that one clip
    // filed wrongly cannot cast doubt on every recording of a game MEGAN already knows.
    let title_is_named = games.iter().any(|g| g.game.aliases.iter().any(|a| mentions(&title, a)));
    let learns_title = obs.title_is_window && !title_is_named;

    let mut evidence: Vec<Evidence> = games
        .iter()
        .zip(&vision)
        .map(|(g, v)| {
            let hits: Vec<&(String, f32)> = g.terms.iter().filter(|(t, _)| mentions(&ocr, t)).collect();
            let hit = |hay: &str| g.game.aliases.iter().find(|a| mentions(hay, a));
            let (metadata, metadata_hit) = if let Some(a) = hit(&title) {
                (META_TITLE, Some(format!("title contains “{a}”")))
            } else if learns_title && g.exemplars.iter().any(|x| x.clip_id != obs.clip_id && x.window.as_deref() == Some(&title)) {
                (META_LEARNED, Some(format!("recorded from “{}”, like clips you sorted here", obs.source_title.unwrap_or("").trim())))
            } else if let Some(a) = hit(&stem) {
                (META_FILENAME, Some(format!("filename contains “{a}”")))
            } else if let Some(a) = hit(&folder) {
                (META_FOLDER, Some(format!("folder is named “{a}”")))
            } else {
                (0.0, None)
            };
            // A clip never counts as evidence for itself.
            let nearest = g.exemplars.iter().filter(|x| x.clip_id != obs.clip_id).map(|x| dot(&mean, &x.vector)).fold(0.0, f32::max);
            Evidence {
                game_id: g.game.id,
                name: g.game.name.clone(),
                score: 0.0,
                vision: *v,
                text: hits.iter().map(|h| h.1).sum::<f32>().min(OCR_CAP),
                text_hits: hits.iter().map(|h| h.0.clone()).take(8).collect(),
                metadata,
                metadata_hit,
                corrections: ((nearest - EXEMPLAR_FROM) / (EXEMPLAR_FULL - EXEMPLAR_FROM)).clamp(0.0, 1.0) * EXEMPLAR_WEIGHT,
            }
        })
        .collect();

    // A recorder that names a window none of your games match is evidence for Other.
    if obs.title_is_window && !title.trim().is_empty() && evidence.iter().all(|e| e.metadata == 0.0) {
        if let Some(i) = games.iter().position(|g| g.game.slug == OTHER) {
            evidence[i].metadata = META_TITLE;
            evidence[i].metadata_hit = Some(format!("recorded from “{}”", obs.source_title.unwrap_or("").trim()));
        }
    }

    let total: Vec<f32> = evidence.iter().map(|e| (e.vision + VISION_FLOOR).ln() + e.text + e.metadata + e.corrections).collect();
    for (e, s) in evidence.iter_mut().zip(softmax(&total)) {
        e.score = s;
    }
    evidence.sort_by(|a, b| b.score.total_cmp(&a.score));
    Some(Prediction { game_id: evidence[0].game_id, confidence: evidence[0].score, evidence })
}

pub fn build_model(game: Game, prompts: Vec<Vec<f32>>, exemplars: Vec<Exemplar>) -> GameModel {
    GameModel { terms: games::ocr_terms(&game), game, prompts, exemplars }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: i64, slug: &str, axis: usize) -> GameModel {
        let mut p = vec![0.0; 4];
        p[axis] = 1.0;
        let g = Game {
            id, slug: slug.into(), name: slug.into(), kind: "builtin".into(), colour: String::new(), enabled: true,
            aliases: if slug == OTHER { vec![] } else { vec![slug.into()] }, prompts: vec![], cover_path: None, art_path: None, logo_path: None,
        };
        build_model(g, vec![p], vec![])
    }
    fn obs<'a>(frames: &'a [Vec<f32>], ocr: &'a str, path: &'a str, title: Option<&'a str>) -> Observation<'a> {
        Observation { clip_id: 1, frames, ocr, path: Path::new(path), source_title: title, title_is_window: title.is_some() }
    }
    fn games() -> Vec<GameModel> {
        vec![game(1, "valorant", 0), game(2, "fortnite", 1), game(3, "minecraft", 2), game(4, OTHER, 3)]
    }

    #[test]
    fn vision_decides_without_any_name() {
        let f = vec![vec![1.0, 0.0, 0.0, 0.0]];
        let p = classify(&games(), &obs(&f, "", "C:/clips/ace.mp4", None)).unwrap();
        assert_eq!(p.game_id, 1);
        assert!(p.confidence > 0.9);
    }

    #[test]
    fn a_filename_alone_never_auto_categorises() {
        let f = vec![vec![0.5; 4]]; // vision sees nothing distinctive
        let p = classify(&games(), &obs(&f, "", "C:/clips/fortnite win.mp4", None)).unwrap();
        assert_eq!(p.game_id, 2);
        assert!(p.confidence < 0.9, "{}", p.confidence);
    }

    #[test]
    fn disagreement_lowers_confidence() {
        let f = vec![vec![1.0, 0.0, 0.0, 0.0]];
        let p = classify(&games(), &obs(&f, "", "C:/clips/x.mp4", Some("Fortnite"))).unwrap();
        assert!(p.confidence < 0.9, "{}", p.confidence);
    }

    #[test]
    fn unknown_window_title_points_to_other() {
        let f = vec![vec![0.5; 4]];
        let p = classify(&games(), &obs(&f, "", "C:/clips/x.mp4", Some("MIMESIS"))).unwrap();
        assert_eq!(p.game_id, 4);
    }

    #[test]
    fn corrections_pull_similar_clips_but_not_the_clip_itself() {
        let f = vec![vec![0.5; 4]];
        let mut g = games();
        g[2].exemplars.push(Exemplar::new(1, vec![0.5; 4], None));
        let own = classify(&g, &obs(&f, "", "C:/clips/x.mp4", None)).unwrap();
        assert!(own.confidence < 0.5);
        g[2].exemplars.push(Exemplar::new(99, vec![0.5; 4], None));
        let p = classify(&g, &obs(&f, "", "C:/clips/x.mp4", None)).unwrap();
        assert_eq!(p.game_id, 3);
        assert!(p.confidence > 0.9);
    }

    #[test]
    fn corrections_teach_the_window_title() {
        let f = vec![vec![0.5; 4]];
        let mut g = games();
        // The example looks nothing like the new clip; only the recorded window matches.
        g[2].exemplars.push(Exemplar::new(99, vec![1.0, 0.0, 0.0, 0.0], Some("Chameleon  ")));
        let p = classify(&g, &obs(&f, "", "C:/clips/x.mp4", Some("Chameleon"))).unwrap();
        assert_eq!(p.game_id, 3);
        // When the picture says another game, the clip is suggested for review rather than sorted.
        let valorant = vec![vec![1.0, 0.0, 0.0, 0.0]];
        g[2].exemplars[0].vector = vec![0.0, 1.0, 0.0, 0.0];
        let p = classify(&g, &obs(&valorant, "", "C:/clips/x.mp4", Some("Chameleon"))).unwrap();
        assert_eq!(p.game_id, 3);
        assert!((0.7..0.9).contains(&p.confidence), "{}", p.confidence);
        // A wrong correction does not compete with a title that names a known game.
        g[2].exemplars.push(Exemplar::new(98, vec![1.0, 0.0, 0.0, 0.0], Some("Fortnite")));
        let p = classify(&g, &obs(&f, "", "C:/clips/x.mp4", Some("Fortnite"))).unwrap();
        assert_eq!(p.game_id, 2);
        assert!(Exemplar::new(1, vec![], Some("general | Discord")).window.is_none());
    }

    #[test]
    fn words_match_whole_words_only() {
        assert!(mentions(&words("5K ACE, ASCENT"), "ace"));
        assert!(!mentions(&words("replace"), "ace"));
        assert!(mentions(&words("Counter-Strike 2"), "counter-strike"));
    }
}
