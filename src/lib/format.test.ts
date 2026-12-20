import { afterEach, describe, expect, it, vi } from "vitest";
import type { Clip } from "./api";
import { ago, bestLabel, bytes, clipLength, clipTitle, clock, damage, footage, percent, plural, recordingLength, scanSummary } from "./format";

const clip = (name: string): Clip => ({
  id: 1, path: `C:\\Clips\\${name}.mp4`, name, ext: "mp4", size: 0, mtime: 0, addedAt: 0, recordedAt: Date.UTC(2026, 10, 3, 18, 30),
  duration: 30, width: 1920, height: 1080, fps: 60, sourceTitle: null, gameId: null, gameSource: null, confidence: null, needsReview: false,
  favourite: false, tags: [], cacheKey: null, indexState: "done", aiState: "none", best: null, moments: [], recording: false,
});

describe("plural", () => {
  it("uses the singular only for one", () => {
    expect(plural(1, "clip")).toBe("1 clip");
    expect(plural(0, "clip")).toBe("0 clips");
    expect(plural(2, "match", "matches")).toBe("2 matches");
  });
});

describe("clipLength", () => {
  it("says seconds, whole minutes, or both", () => {
    expect(clipLength(15)).toBe("15 seconds");
    expect(clipLength(90)).toBe("90 seconds");
    expect(clipLength(60)).toBe("1 minute");
    expect(clipLength(120)).toBe("2 minutes");
    expect(clipLength(150)).toBe("2 min 30 s");
  });
});

describe("damage", () => {
  it("says what's wrong and where", () => {
    expect(damage({ problem: "picture", at: 17.4 })).toBe("The picture breaks up around 0:17.");
    expect(damage({ problem: "short", at: 62 })).toMatch(/^Stops at 1:02\./);
    expect(damage({ problem: "unreadable", at: null })).not.toMatch(/–|null/);
    expect(damage({ problem: "unchecked", at: null })).toBe("Couldn't be checked.");
  });
});

describe("bytes", () => {
  it("picks a unit, with a decimal only for small MB and up", () => {
    expect(bytes(512)).toBe("512 B");
    expect(bytes(1536)).toBe("2 KB");
    expect(bytes(250 * 1024 * 1024)).toBe("250 MB");
    expect(bytes(3.25 * 1024 ** 3)).toBe("3.3 GB");
  });
  it("never shows 1024 of a unit", () => {
    expect(bytes(1024 * 1024 - 1)).toBe("1.0 MB");
  });
});

describe("clock", () => {
  it("shows minutes and seconds, and hours when there are any", () => {
    expect(clock(5)).toBe("0:05");
    expect(clock(65)).toBe("1:05");
    expect(clock(3725)).toBe("1:02:05");
  });
  it("can show tenths without rounding the second up", () => {
    expect(clock(9.96, true)).toBe("0:09.9");
  });
  it("has a placeholder for an unknown time", () => {
    expect(clock(null)).toBe("–:––");
    expect(clock(NaN)).toBe("–:––");
  });
});

describe("footage", () => {
  it("is minutes under an hour, hours after", () => {
    expect(footage(600)).toBe("10 min");
    expect(footage(5400)).toBe("1.5 h");
    expect(footage(36000)).toBe("10 h");
  });
});

describe("bestLabel", () => {
  it("names rounds of three kills or more", () => {
    expect(bestLabel(null)).toBeNull();
    expect(bestLabel(2)).toBeNull();
    expect(bestLabel(3)).toBe("3K");
    expect(bestLabel(5)).toBe("Ace");
    expect(bestLabel(6)).toBe("6K");
    expect(bestLabel(9)).toBe("7K+");
  });
});

describe("percent", () => {
  it("rounds down, so nothing says 100% before it's done", () => {
    expect(percent(0.999)).toBe("99%");
    expect(percent(1)).toBe("100%");
  });
});

describe("clipTitle", () => {
  it("keeps a name you typed", () => {
    expect(clipTitle(clip("insane clutch"))).toEqual({ text: "insane clutch", dated: false });
  });
  it("turns a recorder's name into the window it came from", () => {
    expect(clipTitle(clip("Counter-Strike 2 2026-11-03 18-30-00"))).toEqual({ text: "Counter-Strike 2", dated: false });
  });
  it("puts back what Windows took out of the window title, and drops the version", () => {
    expect(clipTitle(clip("Halo_ Infinite v1.2.3 2026-11-03 18-30-00")).text).toBe("Halo: Infinite");
  });
  it("uses the date when the window is just the game shown under the clip", () => {
    expect(clipTitle(clip("VALORANT 2026-11-03 18-30-00"), "Valorant").dated).toBe(true);
  });
  it("ignores the word compressed at the end", () => {
    expect(clipTitle(clip("ace on bind compressed")).text).toBe("ace on bind");
  });
});

describe("ago", () => {
  afterEach(() => void vi.useRealTimers());
  it("counts back from now", () => {
    vi.useFakeTimers();
    vi.setSystemTime(Date.UTC(2026, 11, 15, 12));
    const now = Date.now();
    expect(ago(null)).toBe("never");
    expect(ago(now - 30_000)).toBe("just now");
    expect(ago(now - 5 * 60_000)).toBe("5 min ago");
    expect(ago(now - 3 * 3600_000)).toBe("3 hours ago");
    expect(ago(now - 86400_000)).toBe("1 day ago");
  });
});

describe("recordingLength", () => {
  it("matches the words on the card in the corner", () => {
    expect(recordingLength(45)).toBe("45 seconds");
    expect(recordingLength(754)).toBe("13 minutes");
    expect(recordingLength(3600)).toBe("1 h");
    expect(recordingLength(4830)).toBe("1 h 21 min");
  });
});

describe("scanSummary", () => {
  it("says a scan with nothing new found nothing, so the button doesn't look broken", () => {
    expect(scanSummary({ added: 0, changed: 0, gone: 0, folders: 1 })).toBe("Scanned 1 folder: no new clips.");
  });
  it("counts what changed", () => {
    expect(scanSummary({ added: 3, changed: 1, gone: 2, folders: 2 })).toBe("Scanned 2 folders: found 3 new clips, 1 clip changed, 2 clips missing.");
    expect(scanSummary({ added: 1, changed: 0, gone: 0, folders: 1 })).toBe("Scanned 1 folder: found 1 new clip.");
  });
  it("says when there was nothing to scan", () => {
    expect(scanSummary({ added: 0, changed: 0, gone: 0, folders: 0 })).toMatch(/^No clips folders could be scanned/);
  });
});
