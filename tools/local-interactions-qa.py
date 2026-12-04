#!/usr/bin/env python3
"""Real isolated Host/ACP group routing and native clipboard-boundary checks.
The ACP is deterministic, NOT a real model. Invoke through isolated-nsh.py.
"""
import argparse
import json
import os
from pathlib import Path
import shlex
import signal
import socket
import subprocess
import sys
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / '.nsh/validation-interactions'
CODE = 'fn local_copy() -> &\'static str { "NSH_LOCAL_CODE" }'
REPLY = '本地复制验收\n\n```rust\n' + CODE + '\n```\n\n只复制代码，不包含围栏或这段说明。'


def main():
    home, data = Path(os.environ['HOME']), Path(os.environ['CODYNC_HOME'])
    assert home.is_relative_to(ROOT / '.nsh/validation-native') and data.is_relative_to(home)
    OUT.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    parser = argparse.ArgumentParser(description='Isolated real-Host native clipboard/group regression; optional bounded live-dialog workbench.')
    parser.add_argument('--workbench', action='store_true', help='Open a separate live native app; no automated system-dialog success verdict.')
    workbench = parser.parse_args().workbench
    mode = 'workbench' if workbench else 'local'
    wire = OUT / f'{mode}-acp-wire.jsonl'
    wire.write_text('')
    scenario = ROOT / '.nsh/validation-visual/local-interactions-scenario.json'
    scenario.parent.mkdir(parents=True, exist_ok=True)
    scenario.write_text(json.dumps([{'prompt': 'NSH_LOCAL_READY', 'reply': REPLY}]))
    env.update(NSH_QA_CONTROLLED='1', NSH_QA_WIRE=str(wire), NSH_QA_VISUAL_SCENARIO=str(scenario))
    report = {'kind': ('native-dialog-workbench' if workbench else 'local-native-interactions'), 'realModel': False, 'success': False,
              'home': str(home), 'clipboardScope': ('normal platform backend; manual verification required' if workbench else 'NSH per-test backend, NOT general system pasteboard')}
    token = ''
    host = native = None
    bots = []
    def api(method, body):
        request = urllib.request.Request(env['CODYNC_URL'] + '/api/' + method, data=json.dumps(body).encode(),
                    headers={'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
        with urllib.request.urlopen(request, timeout=20) as response:
            return json.load(response)
    def history(bot):
        return api('history', {'botId': bot['id'], 'beforeSeq': 9223372036854775807, 'limit': 200})['entries']
    try:
        with (OUT / f'{mode}-host.log').open('w') as log:
            host = subprocess.Popen(['/opt/homebrew/bin/codync-host', 'serve', '--bind', '127.0.0.1', '--port', env['CODYNC_PORT']], cwd=ROOT, env=env, stdout=log, stderr=log, start_new_session=True)
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            if (data / 'token').exists():
                token = (data / 'token').read_text().strip()
                try:
                    report['hostVersion'] = api('hello', {})['version']
                    break
                except OSError:
                    pass
            if host.poll() is not None:
                raise RuntimeError('isolated Host exited')
            time.sleep(.1)
        else:
            raise RuntimeError('Host startup deadline')
        workspace = home / 'workspace'
        workspace.mkdir()
        (workspace / 'qa-native-attachment.txt').write_text('NSH_PICKER_LOCAL_BYTES\n')
        (home / 'exports').mkdir()
        def create(name, member=None):
            command = [sys.executable, str(ROOT / 'tools/controlled-chat-qa.py'), '--agent']
            if member:
                command.append('--room-member=' + member)
            bot = api('createBot', {'name': name, 'backend': 'custom', 'cwd': str(workspace), 'command': shlex.join(command)})['bot']
            bots.append(bot)
            return bot
        copy = create('Native Clipboard QA')
        alpha, beta = create('Alpha', 'Alpha'), create('Beta', 'Beta')
        group = api('createBot', {'kind': 'group', 'name': 'Native Room QA', 'members': [alpha['id'], beta['id']]})['bot']
        bots.append(group)
        report['botIds'] = {bot['name']: bot['id'] for bot in bots}
        api('send', {'botId': copy['id'], 'text': 'NSH_LOCAL_READY'})
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            if any(e['kind'] == 'agent' and e.get('data', {}).get('final') and e['data'].get('text') == REPLY for e in history(copy)):
                break
            time.sleep(.1)
        else:
            raise RuntimeError('copy fixture seed deadline')
        command = [str(Path(env['NSH_REAL_HOME']) / '.local/bin/nsh')]
        actions = OUT / 'workbench-actions.json'
        if workbench:
            if actions.exists(): actions.unlink()
            with socket.socket() as sock:
                sock.bind(('127.0.0.1', 0))
                dev_port = sock.getsockname()[1]
            command += ['dev', 'nsh-client', '--target', 'macos', '--host', '127.0.0.1', '--port', str(dev_port)]
        else:
            command += ['test', 'nsh-client/LocalInteractions.test.tsx', '--target', 'macos']
        with (OUT / f'{mode}-native.log').open('w') as log:
            native = subprocess.Popen(command, cwd=ROOT, env=env, stdout=log, stderr=log, start_new_session=True)
            if workbench:
                (OUT / 'workbench-control.json').write_text(json.dumps({'nativeCliPid': native.pid, 'devPort': dev_port, 'home': str(home), 'selectPath': str(workspace / 'qa-native-attachment.txt'), 'savePath': str(home / 'exports/qa-native-attachment.txt')}, indent=2))
                deadline = time.monotonic() + 240
                while time.monotonic() < deadline and native.poll() is None and not actions.exists(): time.sleep(.2)
                report['workbenchActions'] = json.loads(actions.read_text()) if actions.exists() else {'completed': False, 'blocked': 'bounded workbench deadline'}
                saved = home / 'exports/qa-native-attachment.txt'
                report['savedBytesMatch'] = saved.is_file() and saved.read_bytes() == (workspace / 'qa-native-attachment.txt').read_bytes()
                report['pickerHistory'] = history(copy)
                report['success'] = report['workbenchActions'].get('completed', False) and report['savedBytesMatch']
                return 0 if report['success'] else 1
            report['nativeExitCode'] = native.wait(timeout=210)
        entries = history(group)
        report['groupHistory'] = entries
        records = [json.loads(line) for line in wire.read_text().splitlines()]
        report['routing'] = {}
        for case, expected in [('ALL', {'Alpha', 'Beta'}), ('BETA', {'Beta'}), ('REPLY', {'Beta'}), ('EVERYONE', {'Alpha', 'Beta'})]:
            marker = 'NSH_ROOM_CASE_' + case
            prompted = [e['member'] for e in records if e['event'] == 'room-prompt' and e['marker'] == marker]
            finals = [e for e in entries if e['kind'] == 'agent' and e.get('data', {}).get('final') and marker in e['data'].get('text', '')]
            report['routing'][case] = {'prompted': prompted, 'finalAuthors': [e['data'].get('author') for e in finals]}
            assert set(prompted) == expected and len(prompted) == len(expected), f'{case}: wrong members {prompted}'
            assert {e['data'].get('author') for e in finals} == {report['botIds'][name] for name in expected}, f'{case}: wrong author/lane'
        reply_entry = next(e for e in entries if e['kind'] == 'user' and e.get('data', {}).get('text') == 'NSH_ROOM_CASE_REPLY')
        assert reply_entry['data']['replyTo']['author'] == beta['id'], 'Host quote must resolve the actual Beta author'
        reacted = [e for e in entries if '👍' in e.get('data', {}).get('reactions', [])]
        assert len(reacted) == 1 and reacted[0]['data']['author'] == beta['id'], 'reaction must persist on the quoted Beta room message'
        report['replyAndReactionVerified'] = True
        report['memberOwnChatFinalCounts'] = {member['name']: sum(e['kind'] == 'agent' and bool(e.get('data', {}).get('final')) for e in history(member)) for member in [alpha, beta]}
        assert not any(report['memberOwnChatFinalCounts'].values()), 'room reply leaked into member own chat'
        assert report['nativeExitCode'] == 0, 'native local interactions failed'
        report['success'] = True
    except Exception as error:
        report['error'] = str(error)
    finally:
        if native and native.poll() is None:
            os.killpg(native.pid, signal.SIGTERM)
            try: native.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(native.pid, signal.SIGKILL)
                native.wait()
        report['cleanupErrors'] = []
        for bot in reversed(bots):
            for method in ['stop', 'deleteBot']:
                try: api(method, {'botId': bot['id']})
                except Exception as error: report['cleanupErrors'].append(method + ': ' + str(error))
        if host and host.poll() is None:
            os.killpg(host.pid, signal.SIGTERM)
            try: host.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(host.pid, signal.SIGKILL)
                host.wait()
        report['hostStopped'] = host is None or host.poll() is not None
        (OUT / f'{mode}-report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    print(json.dumps({k: report.get(k) for k in ['success', 'error', 'nativeExitCode', 'routing', 'memberOwnChatFinalCounts', 'hostStopped', 'cleanupErrors']}, ensure_ascii=False, indent=2))
    return 0 if report['success'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
