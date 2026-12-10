#!/usr/bin/env python3
"""Bounded integration fixture for a real official Host in an isolated HOME.
Invoke through isolated-nsh.py. Never uses the production Host or credentials.
"""
import base64
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import struct
import zlib
import uuid
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
HOME = Path(os.environ['HOME']).resolve()
if not HOME.is_relative_to(ROOT / '.nsh' / 'validation-native'):
    raise SystemExit('requires the isolated HOME created by isolated-nsh.py')
STORE = Path(os.environ['CODYNC_HOME'])
BASE = os.environ['CODYNC_URL']
EVIDENCE = ROOT / '.nsh' / 'validation-native'
log = (EVIDENCE / 'official-host.log').open('w')
process = subprocess.Popen(['/opt/homebrew/bin/codync-host', 'serve', '--port', os.environ['CODYNC_PORT'], '--bind', '127.0.0.1'], env=os.environ, stdout=log, stderr=log)
report = {'home': str(HOME), 'codyncHome': str(STORE), 'url': BASE, 'agent': '/usr/bin/false; intentionally no model credentials; no successful model reply claimed'}
try:
    for _ in range(100):
        if process.poll() is not None:
            raise RuntimeError('isolated Host exited')
        try:
            urllib.request.urlopen(BASE + '/health', timeout=1).read()
            if (STORE / 'token').exists():
                break
        except OSError:
            pass
        time.sleep(.1)
    else:
        raise RuntimeError('Host readiness deadline exceeded')
    token = (STORE / 'token').read_text().strip()
    def api(method, body):
        request = urllib.request.Request(BASE + '/api/' + method, data=json.dumps(body).encode(), headers={'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
        with urllib.request.urlopen(request, timeout=20) as response:
            return json.load(response)
    hello = api('hello', {})
    report['version'] = hello.get('version')
    bot = api('createBot', {'name': 'NSH Native QA', 'backend': 'custom', 'command': '/usr/bin/false', 'cwd': str(HOME), 'permission': 'ask', 'skills': [], 'connectors': []})['bot']
    report['createdBot'] = bot
    bot_id = bot['id']
    payload = b'NSH isolated attachment evidence\n'
    upload_id = str(uuid.uuid4())
    report['upload'] = api('upload', {'botId': bot_id, 'uploadId': upload_id, 'name': 'native-qa.txt', 'data': base64.b64encode(payload).decode(), 'offset': 0, 'done': True})
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>2I5B', 80, 50, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress((b'\0' + bytes([83, 130, 110]) * 80) * 50)) + chunk(b'IEND', b'')
    image_id = str(uuid.uuid4())
    report['imageUpload'] = api('upload', {'botId': bot_id, 'uploadId': image_id, 'name': 'native-qa.png', 'data': base64.b64encode(png).decode(), 'offset': 0, 'done': True})
    sent = api('send', {'botId': bot_id, 'text': 'Isolated attachment probe\n\n```rust\nlet native = true;\n```', 'clientNonce': 'native-qa-seed', 'attachments': [upload_id, image_id]})
    report['sent'] = sent
    history = api('history', {'botId': bot_id, 'beforeSeq': 9223372036854775807, 'limit': 200})
    report['historyEntries'] = len(history['entries'])
    (EVIDENCE / 'host-fixture.json').write_text(json.dumps(report, indent=2, ensure_ascii=False))
    if '--inspect' not in sys.argv:
        nsh = str(Path(os.environ['CARGO_HOME']).parent / '.local/bin/nsh')
        tests = ['nsh-client/HostFlow.test.tsx']
        for target in ([[]] if '--headless-only' in sys.argv else [[], ['--target', 'macos']]):
            result = subprocess.run([nsh, 'test', *tests, *target], cwd=ROOT, env=os.environ, timeout=150)
            report.setdefault('uiRuns', []).append({'target': target or ['headless'], 'exitCode': result.returncode})
            if result.returncode:
                raise RuntimeError(f'native flow failed: {target}')
            saved_prefs = json.loads((STORE / 'nsh-prefs.json').read_text())
            assert '对话' in saved_prefs.get('collapsedRosterSections', []), 'roster fold not persisted'
            report.setdefault('persistedRosterFold', []).append({'target': target or ['headless'], 'folded': saved_prefs['collapsedRosterSections']})
        if '--headless-only' not in sys.argv:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
            log.close()
            log = (EVIDENCE / 'bot-settings-restart-host.log').open('w')
            process = subprocess.Popen(['/opt/homebrew/bin/codync-host', 'serve', '--port', os.environ['CODYNC_PORT'], '--bind', '127.0.0.1'], env=os.environ, stdout=log, stderr=log)
            for _ in range(100):
                if process.poll() is not None:
                    raise RuntimeError('restarted isolated Host exited')
                try:
                    urllib.request.urlopen(BASE + '/health', timeout=1).read()
                    if (STORE / 'token').read_text().strip() != token:
                        raise RuntimeError('isolated Host token changed across restart')
                    break
                except OSError:
                    time.sleep(.1)
            else:
                raise RuntimeError('restarted Host readiness deadline exceeded')
            result = subprocess.run([nsh, 'test', 'nsh-client/BotPersistence.test.tsx', '--target', 'macos'], cwd=ROOT, env=os.environ, timeout=60)
            report['botSettingsRestartUiRun'] = {'target': 'macos', 'exitCode': result.returncode}
            if result.returncode:
                raise RuntimeError('Bot settings were not restored after isolated Host restart')
    final_history = api('history', {'botId': bot_id, 'beforeSeq': 9223372036854775807, 'limit': 200})
    report['finalHistory'] = final_history
    report['download'] = api('readUpload', {'botId': bot_id, 'uploadId': upload_id, 'offset': 0})
    assert base64.b64decode(report['download']['data']) == payload
    report['imageDownloadMatches'] = base64.b64decode(api('readUpload', {'botId': bot_id, 'uploadId': image_id, 'offset': 0})['data']) == png
    assert report['imageDownloadMatches']
    if '--inspect' not in sys.argv:
        assert any(entry.get('data', {}).get('replyTo', {}).get('id') for entry in final_history['entries']), 'UI reply quote was not persisted by Host'
finally:
    try:
        request = urllib.request.Request(BASE + '/events?since=0&client=desktop', headers={'Authorization': 'Bearer ' + token})
        roster = []
        with urllib.request.urlopen(request, timeout=5) as events:
            remaining = None
            while True:
                line = events.readline().decode().strip()
                if not line.startswith('data:'):
                    continue
                event = json.loads(line[5:])
                if event.get('type') == 'hello':
                    remaining = event.get('catchUp', 0)
                    if remaining == 0:
                        break
                    continue
                if event.get('type') == 'bot' and not event['bot'].get('deleted'):
                    roster.append(event['bot'])
                if remaining is not None:
                    remaining -= 1
                    if remaining <= 0:
                        break
        report['finalRoster'] = roster
        for entry in roster:
            api('deleteBot', {'botId': entry['id']})
        report['cleanup'] = f'{len(roster)} fixture bots deleted through official API'
    except Exception as error:
        report['cleanupError'] = str(error)
    process.terminate()
    try:
        process.wait(timeout=10)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
    log.close()
    (EVIDENCE / 'host-fixture.json').write_text(json.dumps(report, indent=2, ensure_ascii=False))
