"""Validate and compare complete 8-hour mixed runs produced by beta-load.sh."""
import csv
import math
from pathlib import Path
import re
from statistics import median
import sys


def read_csv(path):
    with path.open() as stream:
        return list(csv.DictReader(stream))


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def summarize(root):
    check((root / 'status').read_text().strip() == 'complete', 'run not complete')
    folder = Path((root / 'run.log').read_text().splitlines()[0])
    check(re.fullmatch(r'target/stability-[A-Za-z0-9]+', str(folder)), 'unexpected run path')
    samples = read_csv(root.parent / folder.name / 'load.csv')
    times = [float(s['elapsed_s']) for s in samples]
    gaps = [b-a for a, b in zip(times, times[1:])]
    check(len(times) == 28801 and min(gaps) > 0 and abs(times[-1]-times[0]-28800) < 1,
          'incomplete sampling')
    cpu = sum(float(s['cpu_pct'])*gap for s, gap in zip(samples[1:], gaps))/sum(gaps)
    cycles = read_csv(root / 'cycles.csv')
    sizes = [100]*2875 + [10, 30, 60, 100]
    check(len(cycles) == len(sizes)*2, 'cycle count')
    closed = cycles[1::2]
    for i, size in enumerate(sizes):
        for j, state in enumerate(('open', 'closed')):
            row = cycles[i*2+j]
            check((int(row['batch']), int(row['windows']), row['state']) == (i+1, size, state),
                  f'bad batch {i+1}')
    check((root / 'observed').read_text().splitlines() ==
          [f'soak-return windows={n}' for n in sizes], 'workspace roundtrips')
    video = (root / 'video.log').read_text().splitlines()
    counts = [sum(line.startswith(prefix) for line in video) for prefix in
              ('audio_buffers=201 ', 'video_buffers=120 ', 'av_median_offset_difference_ms=')]
    check(counts[0] and len(set(counts)) == 1 and len(video) == counts[0]*3, 'video counts')
    hours = [closed[i:i+360] for i in range(0, len(closed), 360)]
    pss = [median(float(r['pss_kib']) for r in h)/1024 for h in hours]
    draws = sorted(float(r['draw_ms']) for r in closed)
    metrics = {
        'samples': len(times), 'max_gap_s': max(gaps),
        'max_sleep_s': max(abs(float(s['sleep_s'])) for s in samples),
        'windows': sum(sizes), 'roundtrips': len(sizes), 'videos': counts[0],
        'CPU_pct': cpu, 'peak_PSS_MiB': max(int(s['pss_kib']) for s in samples)/1024,
        'closed_PSS_change_MiB': pss[-1]-pss[0], 'draw_median_ms': median(draws),
        'draw_p95_ms': draws[math.ceil(.95*len(draws))-1], 'draw_max_ms': draws[-1],
    }
    for field, factor in [('pss_kib', 1024), ('rss_kib', 1024), ('fds', 1), ('threads', 1)]:
        for i, group in enumerate(hours, 1):
            key = field.replace('kib', 'MiB')
            metrics[f'closed_{key}_h{i}'] = median(float(row[field]) for row in group)/factor
    return metrics


if __name__ == '__main__':
    if len(sys.argv) not in (2, 3):
        sys.exit('usage: mixed-report.py CURRENT_REPORT [BASELINE_REPORT]')
    current, *other = [summarize(Path(arg)) for arg in sys.argv[1:]]
    print('metric current' + (' baseline difference' if other else ''))
    for name, value in current.items():
        values = [value]
        if other:
            baseline = other[0][name]
            values.extend([baseline, value-baseline])
        print(name, *(f'{v:.3f}' for v in values))
