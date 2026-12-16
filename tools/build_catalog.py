#!/usr/bin/env python3
"""Builds crates/maatalu-core/data/models.json, Maatalu's model catalogue.

Sources (all MIT-licensed):
- tools/handy-catalog.json: a verbatim copy of the @handy-computer/models package's catalogue
  (v0.5.0, https://github.com/handy-computer/models), as bundled by Handy.
- Meetily's own model lists (https://github.com/Zackriya-Solutions/meetily): compressed
  whisper.cpp builds, Parakeet ONNX builds and its built-in summary models, copied below.
- Cloud providers offered by Handy and Meetily, plus Google Gemini (new in Maatalu).

Run: python3 tools/build_catalog.py
"""
import json, os
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, '..', 'crates', 'maatalu-core', 'data', 'models.json')

FAMILY = {'cohere_v2': 'Cohere', 'cohere_asr': 'Cohere', 'parakeet': 'NVIDIA Parakeet', 'canary': 'NVIDIA Canary',
          'canary_qwen': 'NVIDIA Canary', 'whisper': 'OpenAI Whisper', 'voxtral_realtime': 'Mistral Voxtral',
          'voxtral': 'Mistral Voxtral', 'qwen3_asr': 'Qwen', 'funasr_nano': 'FunASR', 'gigaam': 'GigaAM',
          'granite_speech5_ctc': 'IBM Granite', 'granite_speech': 'IBM Granite', 'granite_speech_nar': 'IBM Granite',
          'medasr': 'Google MedASR', 'sensevoice': 'SenseVoice', 'moonshine': 'Moonshine',
          'moonshine_streaming': 'Moonshine', 'moss': 'MOSS', 'sortformer': 'NVIDIA Sortformer',
          'nemotron3_diar': 'NVIDIA Nemotron', 'ecapa_tdnn': 'SpeechBrain', 'sava': 'SAVA', 'silero_vad': 'Silero',
          'smart_turn': 'Pipecat Smart Turn'}
KIND = {'asr': 'speech', 'diarize': 'speakers', 'vad': 'helper', 'turn': 'helper', 'langid': 'helper'}
# Maatalu's picks for a first run (dictation, meetings, speaker labels, silence)
RECOMMENDED = {'parakeet-tdt-0.6b-v3', 'whisper-large-v3-turbo', 'Nemotron-3-Diarization', 'silero-vad-v6.2'}

def slug(s):
    return ''.join(c if c.isalnum() else '-' for c in s.lower()).strip('-').replace('--', '-')

models = []
handy = json.load(open(os.path.join(HERE, 'handy-catalog.json')))
for m in handy['models']:
    quant = m.get('quant') or next(iter(m['files']))
    f = m['files'].get(quant) or next(iter(m['files'].values()))
    caps = m.get('capabilities') or {}
    models.append({
        'id': m['id'], 'name': m['name'], 'kind': KIND.get(m.get('role'), 'speech'),
        'family': FAMILY.get(m.get('family'), m.get('family') or ''), 'parameters': m.get('parameters') or '',
        'languages': m.get('languages') or [], 'sizeBytes': f['size'],
        'live': bool(caps.get('streaming')), 'speakers': bool(caps.get('diarize')),
        'translate': bool(caps.get('translate')), 'detectsLanguage': bool(caps.get('languageDetection')),
        'license': m.get('license') or '', 'description': m.get('description') or '',
        'engine': 'transcribe-cpp', 'sources': ['handy'], 'curated': bool(m.get('curated')),
        'recommended': m['id'] in RECOMMENDED,
        'download': {'url': f"https://huggingface.co/{m['repository']}/resolve/{m['revision']}/{f['filename']}",
                     'filename': f['filename'], 'sha256': f.get('sha256')},
    })

WHISPER = [('tiny-q5_1', 'Whisper Tiny (q5_1)', 32_200_000), ('base-q5_1', 'Whisper Base (q5_1)', 59_700_000),
           ('small-q5_1', 'Whisper Small (q5_1)', 190_100_000), ('medium-q5_0', 'Whisper Medium (q5_0)', 539_200_000),
           ('large-v3-turbo-q5_0', 'Whisper Large v3 Turbo (q5_0)', 574_000_000),
           ('large-v3-q5_0', 'Whisper Large v3 (q5_0)', 1_080_000_000)]
for key, name, size in WHISPER:
    models.append({'id': f'whisper-{key}', 'name': name, 'kind': 'speech', 'family': 'OpenAI Whisper', 'parameters': '',
                   'languages': ['multi'], 'sizeBytes': size, 'live': False, 'speakers': False, 'translate': True,
                   'detectsLanguage': True, 'license': 'mit',
                   'description': 'Compressed whisper.cpp build: a smaller download for slightly lower accuracy.',
                   'engine': 'whisper-cpp', 'sources': ['meetily'], 'curated': False, 'recommended': False,
                   'download': {'url': f'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-{key}.bin',
                                'filename': f'ggml-{key}.bin', 'sha256': None}})
for mid, name, size, desc, langs in [
        ('parakeet-tdt-0.6b-v3-int8-onnx', 'Parakeet TDT 0.6B v3 int8 (ONNX)', 670_000_000, "Meetily's default: real time on Apple silicon, 25 European languages.", 25),
        ('parakeet-tdt-0.6b-v2-int8-onnx', 'Parakeet TDT 0.6B v2 int8 (ONNX)', 661_000_000, 'English only, smaller decoder.', 1),
        ('parakeet-tdt-0.6b-v3-fp32-onnx', 'Parakeet TDT 0.6B v3 FP32 (ONNX)', 2_554_000_000, 'Full precision: higher accuracy, slower.', 25)]:
    models.append({'id': mid, 'name': name, 'kind': 'speech', 'family': 'NVIDIA Parakeet', 'parameters': '0.6B',
                   'languages': ['multi'] if langs > 1 else ['en'], 'sizeBytes': size, 'live': False, 'speakers': False,
                   'translate': False, 'detectsLanguage': langs > 1, 'license': 'cc-by-4.0', 'description': desc,
                   'engine': 'onnx', 'sources': ['meetily'], 'curated': False, 'recommended': False, 'download': None})
for mid, name, size, desc, url in [
        ('gemma3-1b', 'Gemma 3 1B', 1_019_000_000, 'Fastest; about 1 GB of memory.', 'https://huggingface.co/bartowski/google_gemma-3-1b-it-GGUF/resolve/main/google_gemma-3-1b-it-Q8_0.gguf'),
        ('gemma3-4b', 'Gemma 3 4B', 2_374_000_000, 'Balanced quality and speed; about 3.5 GB of memory.', 'https://huggingface.co/bartowski/google_gemma-3-4b-it-GGUF/resolve/main/google_gemma-3-4b-it-Q4_K_M.gguf'),
        ('qwen3.5-2b', 'Qwen 3.5 2B', 1_221_000_000, "Balanced; Meetily's pick for most computers.", 'https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/main/Qwen3.5-2B-Q4_K_M.gguf'),
        ('qwen3.5-4b', 'Qwen 3.5 4B', 2_614_000_000, "Highest quality of Meetily's built-in models.", 'https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf')]:
    models.append({'id': mid, 'name': name, 'kind': 'summary', 'family': 'Built in (llama.cpp)', 'parameters': '',
                   'languages': ['multi'], 'sizeBytes': size, 'live': False, 'speakers': False, 'translate': False,
                   'detectsLanguage': False, 'license': '', 'description': desc, 'engine': 'llama-cpp',
                   'sources': ['meetily'], 'curated': True, 'recommended': mid == 'qwen3.5-2b',
                   'download': {'url': url, 'filename': url.rsplit('/', 1)[1], 'sha256': None}})
models.append({'id': 'apple-intelligence', 'name': 'Apple Intelligence', 'kind': 'summary', 'family': 'Apple', 'parameters': '',
               'languages': ['multi'], 'sizeBytes': 0, 'live': False, 'speakers': False, 'translate': False, 'detectsLanguage': False,
               'license': '', 'description': 'On newer Macs, nothing to download. Handy uses it to clean up dictation.',
               'engine': 'apple', 'sources': ['handy'], 'curated': True, 'recommended': True, 'download': None})
models.append({'id': 'ollama', 'name': 'Any Ollama model', 'kind': 'summary', 'family': 'Ollama', 'parameters': '',
               'languages': ['multi'], 'sizeBytes': 0, 'live': False, 'speakers': False, 'translate': False, 'detectsLanguage': False,
               'license': '', 'description': "Use Ollama on this computer and pick any model you've pulled.",
               'engine': 'ollama', 'sources': ['meetily'], 'curated': False, 'recommended': False, 'download': None})
for mid, name, src, desc in [
        ('anthropic', 'Anthropic Claude', ['handy', 'meetily'], 'Your key. Summaries and dictation clean-up.'),
        ('openai', 'OpenAI', ['handy', 'meetily'], 'Your key. Summaries, clean-up and cloud transcription.'),
        ('gemini', 'Google Gemini', ['maatalu'], 'Your key. Added for Maatalu; neither reference app has it.'),
        ('groq', 'Groq', ['handy', 'meetily'], 'Your key. Very fast hosted models; also cloud transcription.'),
        ('openrouter', 'OpenRouter', ['handy', 'meetily'], 'Your key. One key for many hosted models.'),
        ('cerebras', 'Cerebras', ['handy'], 'Your key. Fast hosted models.'),
        ('zai', 'Z.ai', ['handy'], 'Your key. Hosted GLM models.'),
        ('deepgram', 'Deepgram', ['meetily'], 'Your key. Cloud transcription.'),
        ('elevenlabs', 'ElevenLabs', ['meetily'], 'Your key. Cloud transcription.'),
        ('openai-compatible', 'Any OpenAI-compatible server', ['handy', 'meetily'], 'Your own endpoint and model, such as LM Studio.')]:
    models.append({'id': mid, 'name': name, 'kind': 'cloud', 'family': name.split()[0], 'parameters': '', 'languages': [],
                   'sizeBytes': 0, 'live': False, 'speakers': False, 'translate': False, 'detectsLanguage': False,
                   'license': '', 'description': desc, 'engine': 'cloud', 'sources': src, 'curated': False,
                   'recommended': False, 'download': None})

ids = [m['id'] for m in models]
assert len(ids) == len(set(ids)), 'duplicate ids'
assert RECOMMENDED <= set(ids), RECOMMENDED - set(ids)
json.dump({'note': 'Built by tools/build_catalog.py from Handy and Meetily (MIT). Sizes are each model\'s default download.',
           'models': models}, open(OUT, 'w'), indent=1, ensure_ascii=False)
open(OUT, 'a').write('\n')
from collections import Counter
print(len(models), dict(Counter(m['kind'] for m in models)))
