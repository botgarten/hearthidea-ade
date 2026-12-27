// Pointer motion shared by the recorder (drags) and the player.
export const inOut = (x) => (x < .5 ? 8 * x ** 4 : 1 - Math.pow(-2 * x + 2, 4) / 2);

/** Position at progress p (0–1) between two points: eased, on a slight arc like a hand moves. */
export function along([x0, y0], [x1, y1], p) {
  const e = inOut(p), bow = Math.sin(e * Math.PI) * Math.hypot(x1 - x0, y1 - y0) * .07;
  return [x0 + (x1 - x0) * e + bow, y0 + (y1 - y0) * e - bow];
}
