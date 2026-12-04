#!/usr/bin/env python3
"""Bounded real Pi model probe. Reuses configured key only via child environment.
Configuration copied to a temporary HOME contains an environment variable name, never a key.
"""
import hashlib
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = Path(os.environ.get('NSH_QA_REPORT_DIR', ROOT / '.nsh/validation-core')).resolve()
assert EVIDENCE.is_relative_to(ROOT / '.nsh'), 'QA reports must stay inside project evidence'
EVIDENCE.mkdir(parents=True, exist_ok=True)
source = Path.home() / '.pi/agent/models.json'
source_bytes = source.read_bytes()
provider = json.loads(source_bytes)['providers']['magpie']
key = provider['apiKey']
if key.startswith('!'):
    raise SystemExit('Shell credential commands are not run by this probe')
key = os.environ.get(key, key)
home = Path(tempfile.mkdtemp(prefix='codync-pi-model-'))
agent_dir = home / '.pi/agent'
agent_dir.mkdir(parents=True)
# Preserve configured provider/model metadata; replace authentication before any file write.
provider['apiKey'] = 'NSH_QA_API_KEY'
(agent_dir / 'models.json').write_text(json.dumps({'providers': {'magpie': provider}}))
(agent_dir / 'settings.json').write_text(json.dumps({'retry': {'enabled': False, 'maxRetries': 0},
    'defaultProvider': 'magpie', 'defaultModel': 'xingchi/gpt-6.1-sol', 'defaultThinkingLevel': 'off'}))
env = os.environ.copy()
env['RUSTUP_HOME'] = env.get('RUSTUP_HOME', str(Path.home() / '.rustup'))
env['CARGO_HOME'] = env.get('CARGO_HOME', str(Path.home() / '.cargo'))
for k in list(env):
    if k.startswith(('CODYNC_', 'CLAUDE_', 'ANTHROPIC_', 'OPENAI_', 'PI_CODING_')):
        env.pop(k)
env.update(HOME=str(home), CODYNC_HOME=str(home / '.codync'), CODYNC_CLOUD='off',
           PI_CODING_AGENT_DIR=str(agent_dir), NSH_QA_API_KEY=key,
           XDG_CONFIG_HOME=str(home / '.config'), XDG_DATA_HOME=str(home / '.local/share'),
           XDG_CACHE_HOME=str(home / '.cache'))
(home / '.nsh').mkdir()
for item in (Path.home() / '.nsh').iterdir():
    if item.name in ('bin', 'runtime', 'runtimes', 'components', 'cache', 'tools'):
        (home / '.nsh' / item.name).symlink_to(item)
if '--host' in sys.argv:
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    store = home / '.codync'
    store.mkdir()
    # Public adapter metadata only; avoid racing the Host's asynchronous registry refresh.
    cached_registry = Path.home() / '.codync/registry.json'
    if cached_registry.is_file():
        registry = json.loads(cached_registry.read_text())
        registry['agents'] = [a for a in registry.get('agents', []) if a.get('id') == 'pi-acp']
        (store / 'registry.json').write_text(json.dumps(registry))
    env.update(CODYNC_PORT=str(port), CODYNC_URL=f'http://127.0.0.1:{port}', CODYNC_DISABLE_ACCOUNT_BOOTSTRAP='1')
    process = subprocess.Popen(['/opt/homebrew/bin/codync-host', 'serve', '--bind', '127.0.0.1', '--port', str(port)],
                               cwd=home, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               text=True, start_new_session=True)
    blocked = threading.Event()
    report = {'kind': 'real-pi-official-host', 'home': str(home), 'success': False,
              'credentials': 'child environment only; no credential copied to any file', 'turns': []}
    events = []
    def log_reader():
        with (EVIDENCE / 'pi-host.log').open('w') as log:
            for line in process.stdout:
                safe = line.replace(key, '[REDACTED]')
                log.write(safe)
                log.flush()
                if any(word in safe.lower() for word in ('rate_limit', 'http 429', 'status 429', 'gateway_queue_full', 'gateway_concurrency_limit')):
                    blocked.set()
    logger = threading.Thread(target=log_reader, daemon=True)
    logger.start()
    bot_id = None
    try:
        for _ in range(120):
            if (store / 'token').is_file(): break
            if process.poll() is not None: raise RuntimeError('Host exited at startup')
            time.sleep(.1)
        token = (store / 'token').read_text().strip()
        def api(method, body):
            request = urllib.request.Request(env['CODYNC_URL'] + '/api/' + method, data=json.dumps(body).encode(),
                headers={'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
            with urllib.request.urlopen(request, timeout=20) as response: return json.load(response)
        report['hostVersion'] = api('hello', {}).get('version')
        bot_id = api('createBot', {'name': 'NSH Real Pi QA', 'backend': 'pi', 'skills': [], 'connectors': []})['bot']['id']
        report['botId'] = bot_id
        request = urllib.request.Request(env['CODYNC_URL'] + '/events?since=0&client=desktop', headers={'Authorization': 'Bearer ' + token})
        stream = urllib.request.urlopen(request, timeout=200)
        def event_reader():
            try:
                for raw in stream:
                    line = raw.decode().strip()
                    if line.startswith('data:'):
                        event = json.loads(line[5:])
                        if event.get('bot', {}).get('id') == bot_id or event.get('entry', {}).get('botId') == bot_id:
                            events.append(event)
            except (OSError, ValueError): pass
        threading.Thread(target=event_reader, daemon=True).start()
        for prompt, expected in [('Send a message in this chat saying exactly NSH_PI_HOST_OK.', 'NSH_PI_HOST_OK'),
            ('What exact marker did you send in the preceding turn? Send that marker followed by SECOND in this chat.', 'SECOND')]:
            sent = api('send', {'botId': bot_id, 'text': prompt})['entry']
            started = time.monotonic()
            while time.monotonic() - started < 90:
                if blocked.is_set(): raise RuntimeError('Provider blocked; no retry')
                history = api('history', {'botId': bot_id, 'beforeSeq': 9223372036854775807, 'limit': 200})['entries']
                finals = [e for e in history if e['seq'] > sent['seq'] and e['kind'] == 'agent' and e.get('data', {}).get('final') is True]
                errors = [e for e in history if e['seq'] > sent['seq'] and e['kind'] == 'notice' and any(w in e.get('data', {}).get('text', '').lower() for w in ('failed', "couldn't start", 'unauthorized', 'rate limit', 'not logged'))]
                if finals:
                    text = '\n'.join(e['data'].get('text', '') for e in finals)
                    if expected not in text: raise RuntimeError('Final reply marker mismatch')
                    report['turns'].append({'prompt': prompt, 'reply': text, 'seconds': round(time.monotonic()-started, 2), 'ids': [e['id'] for e in finals]})
                    break
                if errors: raise RuntimeError(errors[-1]['data'].get('text', 'Agent failure'))
                time.sleep(.3)
            else: raise RuntimeError('90s Host reply deadline; no retry')
        report['history'] = history
        try:
            catalog = api('agentModels', {'backend': 'pi'})
            report['modelCatalog'] = catalog
            report['modelCount'] = len(catalog.get('models', []))
        except Exception as error:
            report['catalogError'] = str(error).replace(key, '[REDACTED]')
        if '--ui' in sys.argv:
            ui_env = env.copy()
            ui_env.pop('NSH_QA_API_KEY', None)
            nsh = str(Path.home() / '.local/bin/nsh')
            native = subprocess.Popen([nsh, 'test', 'nsh-client/RealChat.test.tsx', '--target', 'macos'],
                                      cwd=ROOT, env=ui_env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, start_new_session=True)
            try:
                stdout, stderr = native.communicate(timeout=210)
            finally:
                if native.poll() is None:
                    os.killpg(native.pid, signal.SIGKILL)
                    native.wait(timeout=5)
            output = (stdout + stderr).replace(key, '[REDACTED]')
            (EVIDENCE / 'pi-native.log').write_text(output)
            print(output, flush=True)
            lifecycle = next((line.partition('REAL_LIFECYCLE ')[2] for line in output.splitlines() if line.startswith('REAL_LIFECYCLE ')), None)
            report['nativeLifecycle'] = json.loads(lifecycle) if lifecycle else None
            report['nativeUiExitCode'] = native.returncode
            report['nativeUiHistory'] = api('history', {'botId': bot_id, 'beforeSeq': 9223372036854775807, 'limit': 200})['entries']
            if native.returncode: raise RuntimeError('Real model native UI test failed')
            assert any(e['kind']=='agent' and e.get('data',{}).get('final') is True and e['data'].get('text', '').rstrip('.。!！ \n')=='NSH_NATIVE_REAL_REPLY' for e in report['nativeUiHistory'])
            configured = [e['bot'] for e in events if e.get('bot', {}).get('modelOptions', {}).get('thought_level') == 'high']
            assert configured and configured[-1].get('model', '').endswith('xingchi/gpt-6.1-sol'), 'native model/Thinking not persisted by Host'
            report['nativeModelConfiguration'] = {name: configured[-1].get(name) for name in ('model', 'modelOptions')}
            assert report['nativeLifecycle'] and report['nativeLifecycle']['stop'] and report['nativeLifecycle']['enqueueAndWithdraw'], 'native lifecycle incomplete'
            assert not any(e['kind']=='user' and e.get('data', {}).get('text')=='NSH_REAL_QUEUE_WITHDRAW' for e in report['nativeUiHistory']), 'withdrawn queue entry remained in Host history'
        report['success'] = len(report['turns']) == 2
    except Exception as error:
        report['error'] = str(error).replace(key, '[REDACTED]')
    finally:
        if bot_id:
            try:
                api('stop', {'botId': bot_id})
                api('deleteBot', {'botId': bot_id})
                report['deletedBot'] = True
            except Exception as error: report['cleanupError'] = str(error).replace(key, '[REDACTED]')
        if process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
        try: process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait(timeout=5)
        logger.join(timeout=2)
        report['partialAgentUpdates'] = sum(1 for e in events if e.get('entry', {}).get('kind') == 'agent' and e['entry'].get('data', {}).get('final') is False)
        report['sourceUnchanged'] = hashlib.sha256(source.read_bytes()).digest() == hashlib.sha256(source_bytes).digest()
        (EVIDENCE / 'pi-host-report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2).replace(key, '[REDACTED]'))
        (EVIDENCE / 'pi-host-events.json').write_text(json.dumps(events, ensure_ascii=False, indent=2).replace(key, '[REDACTED]'))
        print(json.dumps({k: report.get(k) for k in ('kind','success','error','hostVersion','partialAgentUpdates','sourceUnchanged','turns')}, ensure_ascii=False, indent=2))
    raise SystemExit(0 if report['success'] else 2)

command = ['/opt/homebrew/bin/pi', '--no-session', '--no-extensions', '--no-mcp', '--no-tools',
           '--provider', 'magpie', '--model', 'xingchi/gpt-6.1-sol', '--thinking', 'off',
           '--mode', 'json', '-p', 'Reply exactly NSH_PI_REAL_OK.']
process = subprocess.Popen(command, cwd=home, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           text=True, start_new_session=True)
report = {'kind': 'real-pi-direct-model', 'model': 'magpie/xingchi/gpt-6.1-sol', 'home': str(home),
          'success': False, 'credentials': 'child environment only; temporary config uses NSH_QA_API_KEY reference'}
try:
    output, _ = process.communicate(timeout=45)
    report['exitCode'] = process.returncode
    messages = []
    for line in output.splitlines():
        try: event = json.loads(line)
        except ValueError: continue
        if event.get('type') == 'message_end' and event.get('message', {}).get('role') == 'assistant':
            messages.append(event['message'])
    report['success'] = process.returncode == 0 and any(m.get('stopReason') == 'stop' and
        'NSH_PI_REAL_OK' in ''.join(c.get('text', '') for c in m.get('content', [])) for m in messages)
except subprocess.TimeoutExpired:
    os.killpg(process.pid, signal.SIGTERM)
    try:
        output, _ = process.communicate(timeout=6)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        output, _ = process.communicate(timeout=5)
    report['error'] = '45s model deadline; no retry'
report['sourceUnchanged'] = hashlib.sha256(source.read_bytes()).digest() == hashlib.sha256(source_bytes).digest()
output = output.replace(key, '[REDACTED]')
(EVIDENCE / 'pi-direct-output.jsonl').write_text(output)
(EVIDENCE / 'pi-direct-report.json').write_text(json.dumps(report, indent=2))
print(json.dumps(report, indent=2))
raise SystemExit(0 if report['success'] else 2)
