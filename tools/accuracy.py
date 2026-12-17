#!/usr/bin/env python3
"""Builds crates/maatalu-core/data/accuracy.json: how accurate each speech model is, from the
Hugging Face Open ASR Leaderboard (https://huggingface.co/spaces/hf-audio/open_asr_leaderboard).

Reads the leaderboard's public tables (the app's /config), matches its models to Maatalu's
catalogue by name, and keeps three word error rates (lower is better):
- meetings: AMI meeting recordings (AMI-Cleaned)
- english: the average across the English short-form test sets
- otherLanguages: the average error rate across the multilingual test languages
Compressed copies in the catalogue (q5_0, q5_1, int8/fp32 ONNX) take the figures of their full-size
original, and say so. Models the leaderboard hasn't measured are left out: the app says "not measured"
rather than guess.

Run before a release: python3 tools/accuracy.py
"""
import datetime, json, os, re, sys, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
CATALOG = os.path.join(HERE, '..', 'crates', 'maatalu-core', 'data', 'models.json')
OUT = os.path.join(HERE, '..', 'crates', 'maatalu-core', 'data', 'accuracy.json')
APP = 'https://hf-audio-open-asr-leaderboard.hf.space'
PAGE = 'https://huggingface.co/spaces/hf-audio/open_asr_leaderboard'
COMPRESSED = re.compile(r'-(q5_0|q5_1|q8_0|int8-onnx|fp32-onnx)$')


def text(cell):
    return re.sub(r'<[^>]+>', '', str(cell)).strip()


def name(cell):
    """'openai/whisper-large-v3 🤗 🌎' -> 'openai/whisper-large-v3'."""
    return text(cell).split(' ')[0]


def table(config, first_headers):
    for c in config['components']:
        if c.get('type') != 'dataframe':
            continue
        v = c['props'].get('value') or {}
        if v.get('headers', [])[:len(first_headers)] == first_headers:
            return v['headers'], v['data']
    sys.exit(f'The leaderboard has no table starting {first_headers}; its layout changed.')


def by_model(headers, rows, col):
    out = {}
    for r in rows:
        if '(' in text(r[col]):  # GPU-batched duplicates such as "(fast-gpu-asr)"
            continue
        full = name(r[col])
        out[full.split('/')[-1].lower().removesuffix('-hf')] = (full, dict(zip(headers, r)))
    return out


def number(v):
    return round(float(v), 2) if v not in (None, '', '—') else None


def main():
    with urllib.request.urlopen(f'{APP}/config', timeout=60) as r:
        config = json.load(r)
    english = by_model(*table(config, ['Rank', 'Rank Δ', 'model', 'Average WER ⬇️']), 2)
    multi = by_model(*table(config, ['Rank', 'Model', 'Average Rank ⬇️', 'Average ER ⬇️']), 1)
    catalog = json.load(open(CATALOG))['models']
    models = {}
    for m in catalog:
        if m['kind'] != 'speech':
            continue
        own = m['id'].lower()
        base = COMPRESSED.sub('', own)
        e = english.get(own) or english.get(base)
        l = multi.get(own) or multi.get(base)
        if not (e or l):
            continue
        models[m['id']] = {
            'leaderboardName': (e or l)[0],
            'measuredOnFullSize': own != base,
            'meetings': number(e[1].get('AMI-Cleaned')) if e else None,
            'english': number(e[1].get('Average WER ⬇️')) if e else None,
            'otherLanguages': number(l[1].get('Average ER ⬇️')) if l else None,
        }
    out = {
        'source': 'Hugging Face Open ASR Leaderboard',
        'url': PAGE,
        'read': datetime.date.today().isoformat(),
        'about': 'Word error rates in percent (lower is better), measured by the leaderboard on the original models. '
                 'meetings = AMI-Cleaned; english = average of the English short-form sets; '
                 'otherLanguages = average error rate across the multilingual languages.',
        'models': models,
    }
    with open(OUT, 'w') as f:
        json.dump(out, f, indent=1, ensure_ascii=False)
        f.write('\n')
    print(f'{len(models)} of {sum(m["kind"] == "speech" for m in catalog)} speech models measured -> {OUT}')


if __name__ == '__main__':
    main()
