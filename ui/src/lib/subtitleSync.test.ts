// SPDX-License-Identifier: MIT OR Apache-2.0
import { describe, it, expect } from 'vitest';
import { matchTiming, type Dialogue } from './subtitleSync';
describe('Dialogue matching', () => {
  const cues: { startMs: number; endMs: number }[] = [];
  const audio: Dialogue = [];
  for (let n = 0; n < 5; n++) {
    const start = 1000 + 11000 * n;
    const levels = Array.from({ length: 1500 }, (_, i) => 19 + ((17 * i) % 4));
    for (let i = 25; i < 1440; i += 23 + ((i * 7 + n * 13) % 53)) {
      const duration = 8 + ((i * 11 + n) % 15);
      cues.push({ startMs: (start + i) * 100, endMs: (start + i + duration) * 100 });
      levels.fill(55, i, i + duration);
    }
    audio.push([start, levels]);
  }
  it('distinguishes delay from sustained frame-rate drift', () => {
    for (const rate of [1, 1.001, 24 / 25, 25 / 24]) {
      const shifted = cues.map(({ startMs, endMs }) => ({
        startMs: (startMs - 4700) / rate,
        endMs: (endMs - 4700) / rate,
      }));
      expect(matchTiming(shifted, audio)).toEqual({ rate, offset: 4700 });
    }
  });
  it('does not move good cues or guess from silence and isolated speech', () => {
    expect(matchTiming(cues, audio)).toEqual({ rate: 1, offset: 0 });
    expect(matchTiming(cues, audio.slice(0, 2))).toBeNull();
    expect(
      matchTiming(
        cues,
        audio.map(([start, levels]) => [start, levels.map(() => 15)]),
      ),
    ).toBeNull();
  });
});
