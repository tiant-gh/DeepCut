// SPDX-License-Identifier: MIT OR Apache-2.0
import { describeMedia } from './collection';
import { byId, formatEta, withPause, type DownloadsSnapshot } from './downloads';
import { formatRate } from './format';
import { groupKey, type Queue, type QueueItem } from './queue';

// The engine reports progress per file but bandwidth per torrent. A season pack
// therefore has one pair of rates and one byte-weighted progress bar.
export function transfers(queue: Queue, snapshot: DownloadsSnapshot | null) {
  const stats = byId(snapshot);
  const groups = new Map<string, QueueItem[]>();
  for (const item of queue.items) {
    if (item.source.startsWith('drift-local:')) continue;
    const key = groupKey(item);
    const group = groups.get(key) ?? [];
    group.push(item);
    groups.set(key, group);
  }
  return [...groups].flatMap(([key, items]) => {
    const first = items[0];
    if (!first) return [];
    const files = items.map((item) => {
      const d = withPause(item.paused, stats.get(item.id));
      const length = d?.length ?? item.sizeBytes;
      const downloaded = d?.downloaded ?? 0;
      const complete = d?.state === 'complete' || (!!length && downloaded >= length);
      return { item, d, length, downloaded, complete };
    });
    const unfinished = files.filter((f) => !f.complete);
    const complete = unfinished.length === 0;
    const sharing = files.some(({ item, d }) => !item.paused && d?.uploading);
    if (complete && !sharing && !snapshot?.keepSharingAfterDownload) return [];
    const paused = (complete ? files : unfinished).every((f) => f.item.paused) && !sharing;
    const known = files.every((f) => !!f.length);
    const total = known ? files.reduce((n, f) => n + (f.length ?? 0), 0) : null;
    const done = files.reduce((n, f) => n + f.downloaded, 0);
    const percent = complete ? 100 : total ? Math.min(99, Math.floor((100 * done) / total)) : null;
    const down = Math.max(...files.map((f) => f.d?.downloadBps ?? 0));
    const up = Math.max(...files.map((f) => f.d?.uploadBps ?? 0));
    const watching = files.some((f) => f.d?.state === 'watching');
    const states = files.map((f) => f.d?.state);
    const eta = down && total && !complete ? formatEta((total - done) / down) : null;
    const status = paused
      ? 'Paused'
      : watching
        ? 'Playing'
        : complete
          ? up
            ? 'Uploading'
            : 'Seeding'
          : down
            ? 'Downloading'
            : states.includes('failed')
              ? 'Retrying'
              : states.includes('connecting')
                ? 'Finding peers'
                : states.includes('starting')
                  ? 'Starting'
                  : states.includes('downloading')
                    ? 'Downloading'
                    : 'Queued';
    const meta = describeMedia(first);
    const title =
      meta.title +
      (items.length > 1
        ? ' · ' + String(items.length) + ' files'
        : meta.episode
          ? ' · ' + meta.sub
          : '');
    const detail = [
      !down || complete ? status : null,
      down ? '↓ ' + formatRate(down) : null,
      up ? '↑ ' + formatRate(up) : null,
      eta ? eta + ' left' : null,
    ]
      .filter(Boolean)
      .join(' · ');
    return [
      {
        key,
        first,
        title,
        ids: items.map((i) => i.id),
        done,
        total,
        percent,
        paused,
        watching,
        detail,
      },
    ];
  });
}
