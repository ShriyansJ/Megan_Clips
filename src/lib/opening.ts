/** The shapes and sums behind the opening. See ui/Opening.tsx. */

/** A cat's-eye pupil around (x, y), `w` and `h` from its middle to its edges. Always the same path commands, so one can turn into another. */
export const pupil = (x: number, y: number, w: number, h: number) => {
  const k = (w * 4) / 3, m = h * 0.4;
  return `path("M ${x} ${y - h} C ${x + k} ${y - m} ${x + k} ${y + m} ${x} ${y + h} C ${x - k} ${y + m} ${x - k} ${y - m} ${x} ${y - h} Z")`;
};

/** MEGAN's eyelids in a box `w` × `h`: shut at 0, open at 1. */
export const lids = (w: number, h: number, open: number) => {
  const x = (v: number) => (v / 58) * w, y = (v: number) => h / 2 + ((v - 23) / 46) * h * open, m = h / 2;
  return `path("M 0 ${m} C ${x(9)} ${y(6)} ${x(19)} ${y(0)} ${x(29)} ${y(0)} C ${x(39)} ${y(0)} ${x(49)} ${y(6)} ${w} ${m} C ${x(49)} ${y(40)} ${x(39)} ${y(46)} ${x(29)} ${y(46)} C ${x(19)} ${y(46)} ${x(9)} ${y(40)} 0 ${m} Z")`;
};

/** A name's letters as people see them, so an emoji or an accented letter rises in one piece. */
export const letters = (name: string) => Array.from(new Intl.Segmenter().segment(name), (s) => s.segment);

/** The name's size: as wide as the window, but never so tall that a short name covers the photo. `wide` is its width at 100px. */
export const nameSize = (wide: number, w: number, h: number) => Math.min((100 * w * 0.93) / Math.max(wide, 1), w * 0.2, h * 0.34);

/** How far to move a photo, drawn `zoom` times its size, so her face is in the middle of the window, or as near as it gets without
 *  showing past the photo's edge. `face` and `focus` are percentages across and down it, and the photo covers the window from `focus`. */
export const aim = (face: number[], focus: number[], [pw, ph]: number[], [w, h]: number[], zoom: number) => {
  const cover = Math.max(w / pw, h / ph), spare = (zoom - 1) / 2;
  const [x, y] = [[w, pw * cover, 0], [h, ph * cover, 1]].map(([win, size, i]) => {
    const at = ((win - size) * focus[i]) / 100 + (size * face[i]) / 100;
    return Math.max(-spare * win, Math.min(spare * win, (win / 2 - at) * zoom));
  });
  return `translate(${x}px, ${y}px) scale(${zoom})`;
};
