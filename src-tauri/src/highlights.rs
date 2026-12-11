//! Finds the moments worth watching by reading a game's own interface, not by guessing.
//!
//! Valorant: your kills are the rows of the kill feed (top right) that run from green to red and carry a
//! yellow outline. From the third kill of a round the row also wears a III, IV, V or VI badge, which tells us
//! about kills that happened before the recording began.
use crate::media::{self, Tools};
use anyhow::Result;
use std::path::Path;

/// Changing how detection works changes this name, which makes every clip be looked at again.
pub const DETECTOR: &str = "valorant-feed-1";
/// Built-in game this works for.
pub const GAME: &str = "valorant";

const FPS: f64 = 4.0;
/// Frames are scaled to this height, so every size below is in pixels of a 1080p screen.
const SCREEN_H: i64 = 1080;
const ROW_SECONDS: f64 = 5.6; // the game keeps a row up for five
const NEW_ROUND: f64 = 35.0; // a kill this long after the last one is in another round
const ROW_STAYS: f64 = 5.5; // rows leave the feed after five seconds
const BADGE_RESET: f64 = 8.0; // rounds are at least this far apart, so a lower badge sooner is a misreading

#[derive(Debug, Clone, PartialEq)]
pub struct Highlights {
    /// When each of your kills happened, in seconds.
    pub kills: Vec<f64>,
    /// Kills in the best round, including ones the badge says happened before the clip started.
    pub best: u32,
}

/// Part of the screen: width, height, then RGB bytes.
pub struct Frame<'a> {
    pub w: usize,
    pub h: usize,
    pub rgb: &'a [u8],
}

impl Frame<'_> {
    fn px(&self, x: usize, y: usize) -> [i32; 3] {
        let i = (y * self.w + x) * 3;
        [self.rgb[i] as i32, self.rgb[i + 1] as i32, self.rgb[i + 2] as i32]
    }
}

pub fn find(tools: &Tools, src: &Path, width: i64, height: i64, duration: f64) -> Result<Highlights> {
    let even = |v: f64| (v / 2.0).round() as i64 * 2;
    let screen_w = even(width as f64 * SCREEN_H as f64 / height.max(1) as f64);
    let (w, h) = (even(screen_w as f64 * 0.40), even(SCREEN_H as f64 * 0.36));
    let filter = format!("fps={FPS},scale={screen_w}:{SCREEN_H}:flags=bilinear,crop={w}:{h}:{}:{}", screen_w - w, SCREEN_H * 6 / 100);
    let mut feed = Feed::default();
    if w < 300 {
        return Ok(feed.finish()); // taller than it is wide: not a game window
    }
    media::raw_frames(tools, src, &filter, (w * h * 3) as usize, duration, |i, rgb| {
        feed.push(i, &Frame { w: w as usize, h: h as usize, rgb });
    })?;
    Ok(feed.finish())
}

// ---------------------------------------------------------------- one frame

#[derive(Debug, Clone, Copy)]
struct Row {
    top: usize,
    /// Where green turns to red.
    arrow: usize,
    /// Share of the outline that is visibly yellower than both sides of it.
    outline: f32,
}

fn green([r, g, b]: [i32; 3]) -> bool {
    r < 160 && g > 165 && b > 115 && g - r > 50 && g - b > 15 && g - b < 75
}
fn red([r, g, b]: [i32; 3]) -> bool {
    r > 185 && g < 125 && b < 135 && r - g > 90
}

/// Every feed row where your team got the kill.
fn rows(f: &Frame) -> Vec<Row> {
    const N: usize = 10; // a run of ten green pixels, a ten pixel arrow, then ten red ones
    let (w, h) = (f.w, f.h);
    // Running totals along each line make "how many green between a and b" a subtraction.
    let stride = w + 1;
    let (mut greens, mut reds) = (vec![0u16; stride * h], vec![0u16; stride * h]);
    for y in 0..h {
        for x in 0..w {
            let p = f.px(x, y);
            let i = y * stride + x;
            greens[i + 1] = greens[i] + green(p) as u16;
            reds[i + 1] = reds[i] + red(p) as u16;
        }
    }
    let count = |t: &[u16], y: usize, a: usize, b: usize| t[y * stride + b.min(w)] - t[y * stride + a];

    // A line votes for x when the colour changes within four pixels of it.
    let span = w - 3 * N + 1;
    let mut votes = vec![false; span * h];
    for y in 0..h {
        for x in 0..span {
            if count(&greens, y, x, x + N) >= 7 && count(&reds, y, x + 2 * N, x + 3 * N) >= 7 {
                votes[y * span + x.saturating_sub(4)..=y * span + (x + 4).min(span - 1)].fill(true);
            }
        }
    }
    let mut found: Vec<(usize, usize, usize, usize)> = Vec::new(); // votes, top, bottom, arrow
    for x in 0..span {
        let arrow = x + N + 5;
        if arrow < 180 || arrow + 60 > w || (0..h).filter(|y| votes[y * span + x]).count() < 18 {
            continue;
        }
        // Rows are solid colour around the arrow, with five lines of game between one row and the next.
        let solid = |y: usize| {
            count(&greens, y, arrow - 16, arrow + 12) + count(&reds, y, arrow - 16, arrow + 12) >= 15 || count(&reds, y, arrow + 5, arrow + 16) >= 8
        };
        let mut run: Option<(usize, usize)> = None;
        for y in 0..=h {
            if y < h && solid(y) {
                run = Some(run.map_or((y, y), |(a, _)| (a, y)));
            } else if let Some((a, b)) = run {
                if y == h || y - b > 3 {
                    let n = (a..=b).filter(|y| votes[y * span + x]).count();
                    if (26..=37).contains(&(b - a + 1)) && n >= 18 {
                        found.push((n, a, b, arrow));
                    }
                    run = None;
                }
            }
        }
    }
    found.sort_by_key(|r| std::cmp::Reverse(r.0));
    // Neighbouring columns describe the same row: keep the strongest, centred on its equals.
    let mut best: Vec<((usize, usize, usize, usize), usize, usize)> = Vec::new();
    for r in found {
        match best.iter_mut().find(|(b, ..)| b.1.abs_diff(r.1) < 24) {
            None => best.push((r, r.3, 1)),
            Some((b, sum, n)) if b.0 == r.0 && b.3.abs_diff(r.3) < 12 => {
                *sum += r.3;
                *n += 1;
            }
            Some(_) => {}
        }
    }
    let mut out: Vec<Row> = best
        .into_iter()
        .filter(|((_, top, bottom, _), ..)| *top >= 7 && bottom + 8 <= h)
        .map(|((_, top, bottom, _), sum, n)| {
            let arrow = sum / n;
            Row { top, arrow, outline: outline(f, top, bottom, arrow) }
        })
        .collect();
    out.sort_by_key(|r| r.top);
    out
}

/// How much of the row is edged by a line yellower than the row inside it and the game outside it.
/// Comparing with both sides is what makes this work over any background. Teammates' rows score zero.
fn outline(f: &Frame, top: usize, bottom: usize, arrow: usize) -> f32 {
    let yellow = |x: usize, y: usize| {
        let [r, g, b] = f.px(x, y);
        (r + g) / 2 - b
    };
    let line = |y: usize, inside: usize, outside: usize| {
        let hits = (arrow - 170..arrow - 50)
            .filter(|&x| yellow(x, y) - yellow(x, inside) > 22 && yellow(x, y) - yellow(x, outside) > 14 && f.px(x, y)[0] > f.px(x, inside)[0] + 12)
            .count();
        hits as f32 / 120.0
    };
    let upper = (top - 3..top + 3).map(|y| line(y, y + 4, y - 3));
    let lower = (bottom - 2..bottom + 4).map(|y| line(y, y - 4, y + 3));
    upper.chain(lower).fold(0.0, f32::max)
}

// ---------------------------------------------------------------- badges

const PATCH_W: usize = 46;
const PATCH_H: usize = 38;
const NUM_W: usize = 24;
const NUM_H: usize = 16;

/// The numerals as the game draws them, averaged from real clips. One hex digit per pixel.
const NUMERALS: [(u32, [&str; NUM_H]); 4] = [
    (3, [
        "000000000000000000000000", "000000000000022100000000", "000000000000023210000000", "000000000000002332000000",
        "000000000003312663100000", "0000001B901CA13BA4210000", "0000002DB12EC13EC4321000", "0000002EC13FC13ED2232000",
        "0000002EC13FC12EC0022000", "0000002EC13FC13FB0001000", "0000002EC13FC13EB0000000", "0000002DC12EC12DB0000000",
        "0000001CA01CA01C90000000", "000000000001000100000000", "000000000000000000000000", "000000000000000000000000",
    ]),
    (4, [
        "000000000000000000000000", "000000000000000000000000", "000000000000023210000000", "000000000000013331000000",
        "000000000000001453100000", "0000000A816A401695310000", "0000001DB16E911BC6321000", "0000002EC12DD23EC4321000",
        "0000002EC00BF56E81122000", "0000002EB007FABD30002000", "0000002DB002FEEB00000000", "0000002DB000CFF800000000",
        "0000001CA0007FD300000000", "0000000870001B9000000000", "000000000000000000000000", "000000000000000000000000",
    ]),
    (5, [
        "000000000000000000000000", "000000000000000000000000", "000000000000022210000000", "000000000000012320000000",
        "000000000000002331100000", "000000006800069432200000", "000000006C601BA323310000", "000000002CC23CB001221000",
        "000000000CE56D7000022000", "0000000008FABD2000011000", "0000000004EEEA0000000000", "0000000001CFE70000000000",
        "00000000007ED20000000000", "00000000001B800000000000", "000000000000000000000000", "000000000000000000000000",
    ]),
    (6, [
        "000000000000000000000000", "000000000000000000000000", "000000000000034110101000", "000000000000024230101000",
        "000000000000123441101000", "0000006C3006C33A92201000", "0000005E900CD32EC4511000", "0000002CE03DC11FD2324000",
        "0000000CF36C801FD0046000", "0000000AF8BC301FE0024000", "00000005EBFA001FE0012000", "00000001BEF6001FD0000000",
        "000000007FC0001FB0000000", "000000000DA0000CA0000000", "000000000000000000000000", "000000000000000000000000",
    ]),
];

struct Patch {
    left: usize,
    rgb: Vec<u8>,
}

/// The area beside the killer's portrait. The portrait is found by its solid yellow backdrop.
fn patch(f: &Frame, row: &Row) -> Option<Patch> {
    let (from, to) = (row.arrow.saturating_sub(440), row.arrow - 120);
    let column = |x: usize| {
        (row.top + 3..row.top + 29)
            .filter(|&y| {
                let [r, g, b] = f.px(x, y);
                r > 185 && g > 190 && (r + g) / 2 - b > 60
            })
            .count()
    };
    let (mut best, mut now) = ((0, 0), (0, 0)); // (yellow pixels, first column)
    let mut last = None;
    for x in from..to {
        let n = column(x);
        if n < 7 {
            continue;
        }
        if last.is_none_or(|l| x - l > 6) {
            now = (0, x);
        }
        now.0 += n;
        last = Some(x);
        if now.0 > best.0 {
            best = now;
        }
    }
    let left = best.1;
    if best.0 == 0 || left < 44 || row.top + PATCH_H > f.h {
        return None;
    }
    let mut rgb = Vec::with_capacity(PATCH_W * PATCH_H * 3);
    for y in row.top..row.top + PATCH_H {
        let i = (y * f.w + left - 44) * 3;
        rgb.extend_from_slice(&f.rgb[i..i + PATCH_W * 3]);
    }
    Some(Patch { left, rgb })
}

/// Zero mean and unit length, so a dot product is a correlation.
fn normalised(mut v: Vec<f32>) -> Vec<f32> {
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    v.iter_mut().for_each(|x| *x -= mean);
    let len = v.iter().map(|x| x * x).sum::<f32>().sqrt() + 1e-6;
    v.iter_mut().for_each(|x| *x /= len);
    v
}
fn correlation(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Reads III to VI from every sighting of a row. Earlier kills have no badge.
fn numeral(patches: &[Patch]) -> Option<u32> {
    let mut lefts: Vec<usize> = patches.iter().map(|p| p.left).collect();
    lefts.sort_unstable();
    let left = *lefts.get(lefts.len() / 2)?;
    let same: Vec<&Patch> = patches.iter().filter(|p| p.left.abs_diff(left) <= 2).collect();
    // The middle value over time drops whatever was moving behind the badge.
    let mut values = vec![0u8; same.len()];
    let mut at = |x: usize, y: usize, c: usize| {
        for (v, p) in values.iter_mut().zip(&same) {
            *v = p.rgb[(y * PATCH_W + x) * 3 + c];
        }
        values.sort_unstable();
        values[values.len() / 2] as f32
    };
    const X: usize = 14;
    const Y: usize = 18;
    let (cw, ch) = (PATCH_W - X, PATCH_H - Y);
    let (mut white, mut glow) = (vec![0.0f32; cw * ch], 0);
    for y in 0..ch {
        for x in 0..cw {
            let (r, g, b) = (at(x + X, y + Y, 0), at(x + X, y + Y, 1), at(x + X, y + Y, 2));
            white[y * cw + x] = ((r.min(g).min(b) - 130.0) / 90.0).clamp(0.0, 1.0);
            glow += (g - r > 35.0 && g > 120.0) as usize;
        }
    }
    let sum: f32 = white.iter().sum();
    if sum < 10.0 || (glow as f32) < 0.2 * (cw * ch) as f32 {
        return None;
    }
    let centre = |f: fn(usize, usize) -> usize| (white.iter().enumerate().map(|(i, v)| v * f(i, cw) as f32).sum::<f32>() / sum).round() as i32;
    let (cx, cy) = (centre(|i, w| i % w), centre(|i, w| i / w));
    let window = |dx: i32, dy: i32| {
        let mut v = Vec::with_capacity(NUM_W * NUM_H);
        for y in 0..NUM_H as i32 {
            for x in 0..NUM_W as i32 {
                let (x, y) = (cx + dx - NUM_W as i32 / 2 + x, cy + dy - NUM_H as i32 / 2 + y);
                let inside = (0..cw as i32).contains(&x) && (0..ch as i32).contains(&y);
                v.push(if inside { white[y as usize * cw + x as usize] } else { 0.0 });
            }
        }
        normalised(v)
    };
    let windows: Vec<Vec<f32>> = (-1..=1).flat_map(|dy| (-2..=2).map(move |dx| (dx, dy))).map(|(dx, dy)| window(dx, dy)).collect();
    NUMERALS
        .iter()
        .map(|(n, art)| {
            let t = normalised(art.iter().flat_map(|l| l.chars().map(|c| c.to_digit(16).unwrap_or(0) as f32)).collect());
            (*n, windows.iter().map(|w| correlation(w, &t)).fold(0.0, f32::max))
        })
        .filter(|(_, score)| *score > 0.7)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n)
}

// ---------------------------------------------------------------- following rows through the clip

const SIG_W: usize = 148;
const SIG_H: usize = 30;

struct Track {
    first: usize,
    last: usize,
    seen: usize,
    arrow: usize,
    /// The victim's name and portrait, which stay put while the row is up.
    sig: Vec<f32>,
    outlines: Vec<f32>,
    patches: Vec<Patch>,
}

#[derive(Default)]
struct Feed {
    live: Vec<Track>,
    kills: Vec<(f64, Option<u32>)>,
}

fn signature(f: &Frame, top: usize) -> Vec<f32> {
    let mut v = Vec::with_capacity(SIG_W * SIG_H);
    for y in top..top + SIG_H {
        for x in f.w - 170..f.w - 170 + SIG_W {
            v.push(f.px(x, y).iter().sum::<i32>() as f32);
        }
    }
    normalised(v)
}

impl Feed {
    fn push(&mut self, i: usize, f: &Frame) {
        let mut used = vec![false; self.live.len()];
        for row in rows(f) {
            let sig = signature(f, row.top);
            let mut best: Option<(usize, f32)> = None;
            for (k, t) in self.live.iter().enumerate() {
                // Past its five seconds a row only continues if it never left the screen.
                let expired = (i - t.first) as f64 > FPS * ROW_SECONDS && i - t.last > 2;
                if used[k] || expired {
                    continue;
                }
                let c = correlation(&t.sig, &sig);
                let same_place = t.arrow.abs_diff(row.arrow) <= 4;
                let score = if same_place { c + 0.3 } else { c };
                if c > (if same_place { 0.35 } else { 0.72 }) && best.is_none_or(|(_, b)| score > b) {
                    best = Some((k, score));
                }
            }
            let k = best.map(|(k, _)| k).unwrap_or_else(|| {
                self.live.push(Track { first: i, last: i, seen: 0, arrow: 0, sig: vec![], outlines: vec![], patches: vec![] });
                used.push(false);
                self.live.len() - 1
            });
            used[k] = true;
            let t = &mut self.live[k];
            (t.last, t.arrow, t.sig) = (i, row.arrow, sig);
            t.seen += 1;
            t.outlines.push(row.outline);
            if row.outline > 0.0 && t.patches.len() < 24 {
                t.patches.extend(patch(f, &row));
            }
        }
        let gone = |t: &Track| (i - t.last) as f64 > FPS * 3.0;
        let (done, live) = std::mem::take(&mut self.live).into_iter().partition(gone);
        self.live = live;
        self.close(done);
    }

    fn close(&mut self, tracks: Vec<Track>) {
        for mut t in tracks {
            t.outlines.sort_by(f32::total_cmp);
            // One frame alone could be a transition; real rows stay up for about twenty.
            if t.seen >= 2 && t.outlines[t.outlines.len() / 2] >= 0.1 {
                self.kills.push((t.first as f64 / FPS, numeral(&t.patches)));
            }
        }
    }

    fn finish(&mut self) -> Highlights {
        let rest = std::mem::take(&mut self.live);
        self.close(rest);
        self.kills.sort_by(|a, b| a.0.total_cmp(&b.0));
        drop_repeats(&mut self.kills);
        let best = rounds(&self.kills).into_iter().map(round_total).max().unwrap_or(0);
        Highlights { kills: self.kills.iter().map(|k| k.0).collect(), best }
    }
}

/// Two kills this close together cannot wear the same badge: the row was lost for a moment and found again.
/// Only up to V: the badges after VI read as VI too, so those repeat in modes with more than six kills.
fn drop_repeats(kills: &mut Vec<(f64, Option<u32>)>) {
    let mut i = 1;
    while i < kills.len() {
        let (at, badge) = kills[i];
        let seen = badge.is_some_and(|n| n <= 5) && kills[..i].iter().rev().take_while(|k| at - k.0 < ROW_STAYS).any(|k| k.1 == badge);
        if seen {
            kills.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Splits kills into rounds: after a long gap, or when the badge starts again from the beginning.
fn rounds(kills: &[(f64, Option<u32>)]) -> Vec<&[(f64, Option<u32>)]> {
    let (mut out, mut start, mut count) = (Vec::new(), 0, 0);
    for (i, (at, badge)) in kills.iter().enumerate() {
        let gap = if i > 0 { at - kills[i - 1].0 } else { 0.0 };
        let reset = match badge {
            None => count >= 2, // a third kill would have worn one
            Some(n) => *n <= count,
        };
        if gap >= NEW_ROUND || (gap >= BADGE_RESET && reset) {
            out.push(&kills[start..i]);
            (start, count) = (i, 0);
        }
        count = badge.unwrap_or(count + 1);
    }
    out.push(&kills[start..]);
    out
}

/// Kills in one round. Each badge says how many kills came before the clip; the most common answer wins,
/// so one misread badge cannot change the count.
fn round_total(kills: &[(f64, Option<u32>)]) -> u32 {
    let mut before: Vec<i64> = kills.iter().enumerate().filter_map(|(i, (_, n))| n.map(|n| n as i64 - (i as i64 + 1))).collect();
    before.sort_unstable();
    let missed = before.iter().copied().max_by_key(|v| (before.iter().filter(|x| *x == v).count(), *v)).unwrap_or(0);
    kills.len() as u32 + missed.max(0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 768;
    const H: usize = 388;

    /// Draws a feed row the way the game does: green, arrow, red, with a name-like pattern at the right.
    fn draw(rgb: &mut [u8], top: usize, arrow: usize, mine: bool, name: usize) {
        let mut set = |x: usize, y: usize, c: [u8; 3]| rgb[(y * W + x) * 3..][..3].copy_from_slice(&c);
        for y in top..top + 32 {
            for x in arrow - 260..W - 20 {
                let edge = y == top || y == top + 31;
                let c = if x >= arrow { [225, 76, 88] } else if mine && edge { [203, 229, 151] } else { [108, 203, 165] };
                set(x, y, c);
            }
            for x in (W - 160..W - 40).filter(|x| (x * name / 7) % 5 == 0 && (8..24).contains(&(y - top))) {
                set(x, y, [250, 250, 250]);
            }
        }
    }
    fn run(scene: impl Fn(usize, &mut [u8])) -> Highlights {
        let mut feed = Feed::default();
        for i in 0..120 {
            let mut rgb = vec![90u8; W * H * 3];
            scene(i, &mut rgb);
            feed.push(i, &Frame { w: W, h: H, rgb: &rgb });
        }
        feed.finish()
    }

    #[test]
    fn counts_your_kills_once_each_and_ignores_teammates() {
        let h = run(|i, rgb| {
            if (20..40).contains(&i) {
                draw(rgb, 32, 560, true, 3);
            }
            if (24..44).contains(&i) {
                // Rows move up when the one above them leaves.
                draw(rgb, if i < 40 { 71 } else { 32 }, 590, false, 5);
            }
            if (60..80).contains(&i) {
                draw(rgb, 32, 575, true, 4);
            }
        });
        assert_eq!(h, Highlights { kills: vec![5.0, 15.0], best: 2 });
    }

    #[test]
    fn an_empty_feed_has_no_highlights() {
        assert_eq!(run(|_, _| {}), Highlights { kills: vec![], best: 0 });
    }

    #[test]
    fn badges_reveal_kills_from_before_the_clip() {
        let k = |n: &[Option<u32>]| n.iter().map(|n| (0.0, *n)).collect::<Vec<_>>();
        assert_eq!(round_total(&k(&[Some(3), Some(4), Some(5)])), 5);
        assert_eq!(round_total(&k(&[None, None, Some(3), Some(4)])), 4);
        assert_eq!(round_total(&k(&[None, Some(3), Some(4), Some(4)])), 5); // the last badge was misread
        assert_eq!(round_total(&k(&[None, None])), 2);
    }

    #[test]
    fn a_badge_starting_over_is_a_new_round() {
        let best = |k: &[(f64, Option<u32>)]| rounds(k).into_iter().map(round_total).collect::<Vec<_>>();
        assert_eq!(best(&[(0.0, Some(6)), (22.0, None)]), vec![6, 1]);
        assert_eq!(best(&[(1.0, None), (2.0, None), (4.0, Some(3)), (20.0, Some(4))]), vec![4]);
        assert_eq!(best(&[(1.0, None), (60.0, None)]), vec![1, 1]);
    }

    #[test]
    fn a_row_lost_and_found_again_counts_once() {
        let mut k = vec![(12.0, None), (20.0, None), (20.2, Some(3)), (24.8, Some(4)), (27.0, Some(4))];
        drop_repeats(&mut k);
        assert_eq!(k.len(), 4);
        let mut k = vec![(1.0, Some(3)), (5.0, Some(6)), (6.0, Some(6)), (9.0, Some(3))];
        drop_repeats(&mut k);
        assert_eq!(k.len(), 4);
    }

    /// Prints what is found in real clips: `MEGAN_CLIPS="a.mp4|b.mp4" cargo test --release real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_clips() {
        let tools = crate::media::find_tools(None).expect("ffmpeg");
        for p in std::env::var("MEGAN_CLIPS").expect("MEGAN_CLIPS").split('|') {
            let h = find(&tools, Path::new(p), 1920, 1080, 60.0).expect("readable");
            println!("{} best {} at {:?}", p, h.best, h.kills);
        }
    }
}
