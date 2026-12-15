import { describe, expect, it } from "vitest";
import { CHERRY_HUE, clashes, hueOf, oklch, safeHue, schemeColour } from "./tint";

/** A photo of `n` pixels, all one colour. */
const photo = (r: number, g: number, b: number, n = 64) => new Uint8ClampedArray(Array.from({ length: n }, () => [r, g, b, 255]).flat());

describe("oklch", () => {
  it("puts white at full lightness with no colour", () => {
    const [L, C] = oklch(255, 255, 255);
    expect(L).toBeCloseTo(1, 3);
    expect(C).toBeCloseTo(0, 3);
  });
  it("puts pure blue at its usual hue", () => {
    expect(oklch(0, 0, 255)[2]).toBeCloseTo(264, 0);
  });
});

describe("hueOf", () => {
  it("finds the colour of a blue photo", () => {
    expect(hueOf(photo(40, 90, 230))).toBeGreaterThan(240);
    expect(hueOf(photo(40, 90, 230))).toBeLessThan(275);
  });
  it("has no colour for a grey photo", () => {
    expect(hueOf(photo(128, 128, 128))).toBeNull();
  });
  it("leaves out skin, so it doesn't turn every photo orange", () => {
    expect(hueOf(photo(224, 172, 140))).toBeNull();
  });
});

describe("safeHue", () => {
  it("keeps the theme away from the colours for warnings and done", () => {
    expect(safeHue(60)).toBe(CHERRY_HUE);
    expect(safeHue(150)).toBe(186);
    expect(safeHue(260)).toBe(260);
  });
});

describe("schemeColour", () => {
  it("knows the built-in schemes", () => {
    expect(schemeColour("ocean")).toMatchObject({ hue: 255, strength: 1 });
    expect(schemeColour("mono").strength).toBe(0);
  });
  it("turns a near-grey colour of your own grey", () => {
    expect(schemeColour("#808082").strength).toBe(0);
  });
  it("keeps a pale colour clearly coloured", () => {
    expect(schemeColour("#ffc0cb").strength).toBeGreaterThan(0.4);
  });
});

describe("clashes", () => {
  it("warns about your own green or orange, not a built-in scheme", () => {
    expect(clashes("#22c55e")).toBe(true);
    expect(clashes("#3b82f6")).toBe(false);
    expect(clashes("cherry")).toBe(false);
  });
});
