// SPDX-License-Identifier: MIT OR Apache-2.0
import type { CueDto } from './bindings/CueDto';

// Start in tenths of a second, then one loudness estimate per tenth.
export type Dialogue = [number, number[]][];
export type Timing = { rate: number; offset: number };
export const originalTiming: Timing = { rate: 1, offset: 0 };
const radius = 600; // ±60 seconds in addition to frame rate correction.

// Suppress slow changes (soundtrack and background noise), then integrate.
// This makes scoring a candidate cue a pair of array lookups.
function contrast(levels: number[]) {
  const sum = new Float64Array(levels.length + 1);
  levels.forEach((x, i) => {
    sum[i + 1] = (sum[i] ?? 0) + x;
  });
  const out = new Float64Array(sum.length);
  let energy = 0;
  levels.forEach((x, i) => {
    const a = Math.max(0, i - 30),
      b = Math.min(levels.length, i + 31);
    const delta = Math.max(-20, Math.min(20, x - ((sum[b] ?? 0) - (sum[a] ?? 0)) / (b - a)));
    energy += delta * delta;
    out[i + 1] = (out[i] ?? 0) + delta;
  });
  return { out, deviation: Math.sqrt(energy / levels.length) };
}

/** Only apply corrections supported by independent parts of the movie. */
export function matchTiming(
  cues: readonly Pick<CueDto, 'startMs' | 'endMs'>[],
  audio: Dialogue,
): Timing | null {
  if (cues.length < 20 || audio.length < 3) return null;
  const sections = audio
    .map(([start, levels]) => ({ start, width: levels.length, ...contrast(levels) }))
    .filter((s) => s.deviation > 0.8);
  if (sections.length < 3) return null;
  let best: (Timing & { score: number }) | undefined;
  // 23.976, 24 and 25 fps releases can drift by minutes over a film.
  for (const rate of [
    1,
    1.001,
    1 / 1.001,
    25 / 24,
    24 / 25,
    (25 * 1.001) / 24,
    24 / (25 * 1.001),
  ]) {
    const curves: Float64Array[] = [];
    for (const { start, width, out, deviation } of sections) {
      const curve = new Float64Array(2 * radius + 1);
      let count = 0;
      for (const cue of cues) {
        const from = Math.round((cue.startMs * rate) / 100) - start;
        const to = Math.round((cue.endMs * rate) / 100) - start;
        if (to < -radius || from >= width + radius || to - from < 3 || to - from > 120) continue;
        if (from >= 0 && from < width) count++;
        for (let d = Math.max(-radius, 1 - to); d <= Math.min(radius, width - 1 - from); d++) {
          curve[d + radius] =
            (curve[d + radius] ?? 0) +
            (out[Math.min(width, to + d)] ?? 0) -
            (out[Math.max(0, from + d)] ?? 0);
        }
      }
      if (count < 8) continue;
      const weight = deviation * Math.sqrt(count * 18);
      for (let i = 0; i < curve.length; i++) curve[i] = (curve[i] ?? 0) / weight;
      curves.push(curve);
    }
    if (curves.length < 3) continue;
    for (let i = 0; i <= radius * 2; i++) {
      let score = 0,
        agree = 0;
      for (const curve of curves) {
        const v = curve[i] ?? 0;
        // Soften loud outliers without making nearby offsets tie.
        score += 10 * Math.asinh(v / 10);
        if (v > 1.4) agree++;
      }
      if (agree < 3) continue;
      score /= Math.sqrt(curves.length);
      if (rate !== 1) score -= 0.7;
      if (!best || score > best.score) best = { score, rate, offset: (i - radius) * 100 };
    }
  }
  if (!best || best.score < 5.5) return null;
  return { rate: best.rate, offset: Math.abs(best.offset) <= 300 ? 0 : best.offset };
}
