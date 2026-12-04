#!/usr/bin/env python3
"""Normal bilingual chat/layout fixture through a REAL isolated Host + controlled ACP.

All replies and artwork are deterministic visual fixtures, NOT model output.
Run with tools/isolated-nsh.py; never connects to the production Host/account.
"""
import base64
import json
import math
import os
from pathlib import Path
import shlex
import signal
import struct
import subprocess
import sys
import time
import urllib.request
import uuid
import zlib

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / '.nsh/validation-visual'
SCENARIO = [
    {'prompt': '我们先把聊天页做得更清楚。',
     'reply': '可以。让对话成为主区域，把操作放到需要的位置。\n\nWe can keep the layout calm and familiar.'},
    {'prompt': 'Keep the interface compact, but leave enough room for longer messages. Please suggest a few practical changes, explain the spacing, and include a small code example. 中文和 English 混排时，也要保持自然的行距。',
     'reply': '**排版建议 · A quieter conversation**\n\n短消息保持紧凑，长消息按内容换行；正文与输入框使用同一条内容列。\n\n- 用户在右，助手在左\n- 操作按需出现，附件保留原比例\n\n```rust\nfn chat_width(available: f32) -> f32 {\n    available.min(820.0)\n}\n```'},
    {'prompt': '这张海边插画的比例合适吗？\nPlease keep the image in proportion.',
     'reply': '合适。原图是 **640 × 400**，这里按 320 × 200 显示；没有拉伸，也没有放大小图。'},
]


def artwork():
    """640x400 multicolor illustration (not a 1px swatch or a claimed photograph)."""
    width, height = 640, 400
    rows = []
    for y in range(height):
        row = bytearray()
        for x in range(width):
            t = y / height
            color = (round(190 + 38 * t), round(215 + 15 * t), round(226 - 12 * t))
            if (x - 485) ** 2 + (y - 84) ** 2 < 31 ** 2:
                color = (249, 226, 172)
            ridge = 181 - 34 * math.sin(x / 100) - 17 * math.sin(x / 39)
            if y > ridge:
                color = (132, 165, 162)
            if y > 214:
                wave = 3 * math.sin(x / 30 + y / 9)
                color = (round(91 + wave + (y - 214) / 7), round(153 + wave), round(174 + wave))
            if y > 330 + 12 * math.sin(x / 90):
                color = (222, 209, 176)
            if 145 < x < 246 and 259 < y < 270 and x - 145 > (y - 259) * 2 and 246 - x > (y - 259) * 2:
                color = (246, 239, 220)
            if 193 < x < 197 and 179 < y < 261:
                color = (68, 86, 94)
            if 199 < x < 199 + (y - 180) * .62 and 181 < y < 252:
                color = (245, 240, 223)
            if 48 < x < 126 and 297 < y < 307:
                color = (151, 120, 90)
            if 52 < x < 57 and 305 < y < 339 or 116 < x < 121 and 305 < y < 339:
                color = (143, 115, 86)
            row.extend(color)
        rows.append(b'\0' + row)
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>2I5B', width, height, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(b''.join(rows))) + chunk(b'IEND', b'')


def main():
    home = Path(os.environ['HOME'])
    data = Path(os.environ['CODYNC_HOME'])
    assert home.is_relative_to(ROOT / '.nsh/validation-native'), 'use tools/isolated-nsh.py'
    assert data.is_relative_to(home), 'CODYNC_HOME must be isolated'
    OUT.mkdir(parents=True, exist_ok=True)
    scenario = OUT / 'scenario.json'
    scenario.write_text(json.dumps(SCENARIO, ensure_ascii=False, indent=2) + '\n')
    (OUT / 'harbor-illustration.png').write_bytes(artwork())
    env = os.environ.copy()
    env.update(CODYNC_CLOUD='off', NSH_QA_CONTROLLED='1', NSH_QA_VISUAL_SCENARIO=str(scenario), NSH_QA_WIRE=str(OUT / 'visual-acp-wire.jsonl'))
    (OUT / 'visual-acp-wire.jsonl').write_text('')
    report = {'kind': 'normal-bilingual-visual-fixture', 'realModel': False, 'home': str(home), 'success': False, 'theme': 'light', 'viewport': [1200, 800], 'imagePixels': [640, 400]}
    host = None
    token = ''
    created = []
    def api(method, body):
        request = urllib.request.Request(env['CODYNC_URL'] + '/api/' + method, data=json.dumps(body).encode(), headers={'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
        with urllib.request.urlopen(request, timeout=30) as response:
            return json.load(response)
    try:
        with (OUT / 'host.log').open('w') as log:
            host = subprocess.Popen(['/opt/homebrew/bin/codync-host', 'serve', '--bind', '127.0.0.1', '--port', env['CODYNC_PORT']], cwd=ROOT, env=env, stdout=log, stderr=log, start_new_session=True)
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline and not (data / 'token').exists():
            if host.poll() is not None:
                raise RuntimeError('isolated Host exited')
            time.sleep(.1)
        token = (data / 'token').read_text().strip()
        report['hostVersion'] = api('hello', {}).get('version')
        command = shlex.join([sys.executable, str(ROOT / 'tools/controlled-chat-qa.py'), '--agent'])
        for name, color, shape, section in [('Mira', 'orange', 'squircle', '视觉验收 · fixture · 非模型'), ('Scout', 'blue', 'circle', '其他对话'), ('笔记助手', 'purple', 'hex', '其他对话')]:
            bot = api('createBot', {'name': name, 'backend': 'custom', 'command': command, 'cwd': str(home), 'section': section, 'avatarColor': color, 'avatarShape': shape, 'permission': 'ask', 'skills': [], 'connectors': []})['bot']
            created.append(bot['id'])
        bot_id = created[0]
        upload_id = str(uuid.uuid4())
        image = (OUT / 'harbor-illustration.png').read_bytes()
        api('upload', {'botId': bot_id, 'uploadId': upload_id, 'name': 'harbor-illustration.png', 'data': base64.b64encode(image).decode(), 'offset': 0, 'done': True})
        for index, turn in enumerate(SCENARIO):
            api('send', {'botId': bot_id, 'text': turn['prompt'], 'clientNonce': f'visual-fixture-{index}', 'attachments': [upload_id] if index == 2 else []})
            deadline = time.monotonic() + 35
            while time.monotonic() < deadline:
                entries = api('history', {'botId': bot_id, 'beforeSeq': 9223372036854775807, 'limit': 100}).get('entries', [])
                if any(e.get('kind') == 'agent' and e.get('data', {}).get('text') == turn['reply'] and e.get('data', {}).get('final') is True for e in entries):
                    break
                time.sleep(.2)
            else:
                raise RuntimeError(f'visual fixture turn {index + 1} did not finish')
        report['entries'] = [{'id': e['id'], 'kind': e['kind'], 'final': e.get('data', {}).get('final')} for e in entries if e.get('kind') in ('user', 'agent')]
        report['botId'] = bot_id
        with (OUT / 'native-test.log').open('w') as log:
            test = subprocess.run([str(Path(env['NSH_REAL_HOME']) / '.local/bin/nsh'), 'test', 'nsh-client/NormalScene.test.tsx', '--target', 'macos'], cwd=ROOT, env=env, stdout=log, stderr=log, timeout=180)
        report['nativeExitCode'] = test.returncode
        if test.returncode:
            raise RuntimeError('normal scene native test failed; see native-test.log')
        if '--reference' in sys.argv:
            with (OUT / 'official-reference-run.log').open('w') as log:
                reference = subprocess.run([sys.executable, str(ROOT / 'tools/official-reference-qa.py')], cwd=ROOT, env=env, stdout=log, stderr=log, timeout=150)
            report['officialReferenceExitCode'] = reference.returncode
            report['referencePaired'] = False
            report['referenceMode'] = 'official standalone story, not the same conversation'
        report['success'] = True
    except Exception as error:
        report['error'] = f'{type(error).__name__}: {error}'
    finally:
        if token and host and host.poll() is None:
            for bot_id in reversed(created):
                try:
                    api('stop', {'botId': bot_id})
                    api('deleteBot', {'botId': bot_id})
                except Exception:
                    report.setdefault('cleanupFailures', []).append(bot_id)
        if host and host.poll() is None:
            os.killpg(host.pid, signal.SIGTERM)
            try:
                host.wait(timeout=8)
            except subprocess.TimeoutExpired:
                os.killpg(host.pid, signal.SIGKILL)
                host.wait()
        report['hostStopped'] = host is None or host.poll() is not None
        (OUT / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
        print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report['success'] else 1


if __name__ == '__main__':
    sys.exit(main())
