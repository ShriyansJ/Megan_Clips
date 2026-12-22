import { describe, expect, it } from "vitest";
import { aim, letters, lids, nameSize, pupil } from "./opening";

/** The path's commands without its numbers: two shapes only turn into each other smoothly when these match. */
const commands = (path: string) => path.replace(/-?\d[\d.e-]*/g, "#");

describe("the opening", () => {
  it("keeps one kind of path however wide the eye or the pupil is", () => {
    expect(commands(pupil(720, 450, 0, 0))).toBe(commands(pupil(730.5, 450, 1368, 1440)));
    expect(commands(lids(580, 460, 0))).toBe(commands(lids(580, 460, 1)));
  });
  it("opens the pupil past every corner of the window", () => {
    for (const [w, h] of [[1440, 900], [960, 620], [3440, 1440], [1080, 1920]]) {
      // The curve's own width at the height of a corner, found by walking along it.
      const [pw, ph] = [w * 0.95, h * 1.6], k = (pw * 4) / 3, at = (a: number, b: number, c: number, d: number, t: number) => a * (1 - t) ** 3 + 3 * b * (1 - t) ** 2 * t + 3 * c * (1 - t) * t * t + d * t ** 3;
      const edge = Array.from({ length: 2000 }, (_, i) => i / 2000).find((t) => at(-ph, -ph * 0.4, ph * 0.4, ph, t) >= -h / 2)!;
      expect(at(0, k, k, 0, edge)).toBeGreaterThan(w / 2);
    }
  });
  it("looks at her face, but never past the edge of the photo", () => {
    const at = (...a: Parameters<typeof aim>) => aim(...a).match(/-?[\d.]+/g)!.map(Number);
    const size = [1000, 1000], win = [1000, 1000];
    expect(at([50, 50], [50, 50], size, win, 1.6)).toEqual([0, 0, 1.6]);
    expect(at([60, 40], [50, 50], size, win, 1.6)[0]).toBeCloseTo(-160);
    expect(at([60, 40], [50, 50], size, win, 1.6)[1]).toBeCloseTo(160);
    expect(at([95, 2], [50, 50], size, win, 1.6)[0]).toBeCloseTo(-300); // all the spare photo there is
    expect(at([95, 2], [50, 50], size, win, 1.6)[1]).toBeCloseTo(300);
    expect(at([50, 20], [50, 0], [1000, 2000], win, 1.6)[1]).toBeCloseTo(160); // a tall photo, kept to its top
  });
  it("splits a name into letters, not halves of emoji", () => {
    expect(letters("MEGAN")).toEqual(["M", "E", "G", "A", "N"]);
    expect(letters("é👩‍🚀x")).toEqual(["é", "👩‍🚀", "x"]);
  });
  it("fits long names across the window and keeps short ones from filling it", () => {
    expect(nameSize(2000, 1440, 900)).toBeCloseTo(66.96);
    expect(nameSize(60, 1440, 900)).toBe(288);
    expect(nameSize(60, 3440, 600)).toBeCloseTo(204);
    expect(nameSize(0, 1440, 900)).toBe(288);
  });
});
