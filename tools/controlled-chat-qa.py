#!/usr/bin/env python3
"""Deterministic ACP fixture + real isolated official Host/native UI. NOT a model test.

Run via tools/isolated-nsh.py python3 tools/controlled-chat-qa.py.
Only generated QA messages/ACP state are recorded; MCP credentials are never logged.
"""
import hashlib
import json
import mimetypes
import os
from pathlib import Path
import re
import signal
import shlex
import subprocess
import sys
import threading
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / '.nsh/validation-core'
OUT.mkdir(parents=True, exist_ok=True)
WIRE = Path(os.environ.get('NSH_QA_WIRE', OUT / 'controlled-acp-wire.jsonl'))
if not WIRE.resolve().is_relative_to(ROOT / '.nsh'):
    raise RuntimeError('wire evidence must stay under project .nsh')


def agent():
    if os.environ.get('NSH_QA_CONTROLLED') != '1':
        raise RuntimeError('fixture requires explicit isolated QA environment')
    lock = threading.Lock()
    pending = {}
    session = {'id': 'controlled-session', 'model': 'qa-small', 'thinking': 'low', 'servers': []}
    cancel = threading.Event()
    runtime_gate = os.environ.get('NSH_QA_RUNTIME_GATE')
    if runtime_gate:
        runtime_gate = Path(runtime_gate).resolve()
        if not runtime_gate.is_relative_to(ROOT / '.nsh/validation-native'):
            raise RuntimeError('runtime gate must stay in the isolated evidence tree')
    visual_path = os.environ.get('NSH_QA_VISUAL_SCENARIO')
    if visual_path and not Path(visual_path).resolve().is_relative_to(ROOT / '.nsh/validation-visual'):
        raise RuntimeError('visual scenario must use generated isolated evidence')
    visual = json.loads(Path(visual_path).read_text()) if visual_path else []

    def emit(value):
        with lock:
            print(json.dumps(value), flush=True)

    def record(event, **fields):
        with lock:
            with WIRE.open('a') as stream:
                stream.write(json.dumps({'event': event, **fields}) + '\n')

    def options():
        return [{'id': 'thought_level', 'name': 'Thinking', 'category': 'thought_level', 'type': 'select',
                 'currentValue': session['thinking'],
                 'options': [{'value': value, 'name': value.title()} for value in ('low', 'high')]}]

    def notify(text):
        emit({'jsonrpc': '2.0', 'method': 'session/update', 'params': {'sessionId': session['id'],
              'update': {'sessionUpdate': 'agent_message_chunk', 'content': {'type': 'text', 'text': text}}}})

    def chat(text, tool="send_message", arguments=None):
        server = next(s for s in session['servers'] if s['name'] == 'chat')
        env = os.environ.copy()
        values = server.get('env', [])
        env.update(values if isinstance(values, dict) else {v['name']: v['value'] for v in values})
        process = subprocess.Popen([server['command'], *server.get('args', [])], stdin=subprocess.PIPE,
                                   stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, env=env)
        try:
            def request(ident, method, params):
                process.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': ident, 'method': method, 'params': params}) + '\n')
                process.stdin.flush()
                while True:
                    line = process.stdout.readline()
                    if not line:
                        raise RuntimeError('chat MCP exited')
                    answer = json.loads(line)
                    if answer.get('id') == ident:
                        if 'error' in answer or answer.get('result', {}).get('isError'):
                            detail=json.dumps(answer.get('error', answer.get('result', {}))).lower()
                            reason=next((r for r in ('no such file','not found','unknown tool','permission','timed out','not connected') if r in detail),'other')
                            for k,v in env.items():
                                if len(v)>=4 and any(w in k.lower() for w in ('token','secret','key','auth','grant')):
                                    detail=detail.replace(v.lower(), '<redacted>')
                            for arg in server.get('args', []):
                                if len(arg)>=8:detail=detail.replace(arg.lower(), '<argument>')
                            detail=re.sub(r'https?://[^\s"<>]+', '<url>', detail)
                            detail=re.sub(r'[a-z0-9_+/=.-]{32,}', '<opaque>', detail)
                            record('chat-tool-rejected', tool=tool, reason=reason, detail=detail[:400])
                            raise RuntimeError('chat MCP rejected fixture message')
                        return answer.get('result')
            request(1, 'initialize', {'protocolVersion': '2024-11-05', 'capabilities': {},
                                      'clientInfo': {'name': 'NSH controlled QA', 'version': '1'}})
            process.stdin.write(json.dumps({'jsonrpc': '2.0', 'method': 'notifications/initialized'}) + '\n')
            process.stdin.flush()
            if tool == 'send_file':
                listing=request(2, 'tools/list', {})
                record('chat-file-tools', names=[t.get('name') for t in listing.get('tools', [])], schema=[{'properties': list(t.get('inputSchema', {}).get('properties', {})), 'required': t.get('inputSchema', {}).get('required', [])} for t in listing.get('tools', []) if t.get('name') == 'send_file'])
            request(3, 'tools/call', {'name': tool, 'arguments': arguments if arguments is not None else {'text': text}})
            record('chat-delivered', text=text, tool=tool)
        finally:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()

    def prompt(ident, params):
        try:
            text = '\n'.join(p.get('text', '') for p in params.get('prompt', []) if p.get('type') == 'text')
            queue_home = os.environ.get('NSH_QA_QUEUE_HOME')
            queue_markers = re.findall(r'NSH_QUEUE_(?:FIRST|WITHDRAW|KEEP)_[a-f0-9-]{36}', text)
            if queue_home and queue_markers:
                home = Path(queue_home).resolve()
                if home.parent != ROOT / '.nsh/validation-native' or Path(os.environ['CODYNC_HOME']).resolve() != home / '.codync':
                    raise RuntimeError('queue fixture requires its own isolated HOME')
                marker = queue_markers[-1]
                messages = re.findall(r'\[Codync: message ([a-f0-9-]{36})\]', text)
                record('queue-prompt', marker=marker, pid=os.getpid(), requestId=ident,
                       userEntryId=messages[-1] if messages else None)
                notify(marker + '_PARTIAL ')
                if marker.startswith('NSH_QUEUE_FIRST_'):
                    gates = home / 'queue-gates'
                    (gates / 'first-started').write_text(json.dumps({'marker': marker, 'requestId': ident}))
                    deadline = time.monotonic() + 30
                    while not (gates / 'release-first').exists():
                        if cancel.wait(0.02) or time.monotonic() >= deadline:
                            raise RuntimeError('queue gate cancelled or timed out; no retry')
                    record('queue-gate-released', marker=marker)
                notify(marker + '_DONE')
                record('queue-final', marker=marker, requestId=ident)
                emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'end_turn'}})
                return
            permission_home = os.environ.get('NSH_QA_PERMISSION_HOME')
            permission_markers = re.findall(r'NSH_PERMISSION_CASE_[a-f0-9-]{36}', text)
            if permission_home and permission_markers:
                home = Path(permission_home).resolve()
                if home.parent != ROOT / '.nsh/validation-native' or Path(os.environ['CODYNC_HOME']).resolve() != home / '.codync':
                    raise RuntimeError('permission fixture requires its own isolated HOME')
                marker = permission_markers[-1]
                record('permission-agent-started', pid=os.getpid(), marker=marker)
                for index, expected in enumerate(('allow-once', 'reject-once')):
                    permission_id = f'{marker}-request-{index}'
                    tool_id = f'{marker}-tool-{index}'
                    done, response = threading.Event(), {}
                    pending[permission_id] = (done, response)
                    request = {'jsonrpc': '2.0', 'id': permission_id, 'method': 'session/request_permission',
                               'params': {'sessionId': session['id'], 'toolCall': {'toolCallId': tool_id,
                               'title': f'NSH inert permission fixture {index}', 'kind': 'other',
                               'rawInput': {'fixture': 'no tool is executed'}},
                               'options': [{'optionId': 'allow-once', 'name': 'Allow once', 'kind': 'allow_once'},
                                           {'optionId': 'reject-once', 'name': 'Reject once', 'kind': 'reject_once'}]}}
                    record('permission-request-wire', pid=os.getpid(), marker=marker, wire=request)
                    emit(request)
                    if not done.wait(30):
                        raise RuntimeError('permission response deadline; no retry')
                    record('permission-response-wire', pid=os.getpid(), marker=marker, wire=response)
                    if response.get('id') != permission_id or response.get('result') != {'outcome': {'outcome': 'selected', 'optionId': expected}}:
                        raise RuntimeError('permission identity or selected outcome mismatch')
                notify(marker + '_DONE')
                emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'end_turn'}})
                record('permission-turn-complete', marker=marker, toolExecuted=False)
                return
            attachment_home = os.environ.get('NSH_QA_ATTACHMENT_HOME')
            attachment_markers = re.findall(r'NSH_ATTACHMENT_CASE_[a-f0-9-]{36}', text)
            if attachment_home and attachment_markers:
                record('attachment-agent-started', pid=os.getpid())
                home = Path(attachment_home).resolve()
                if home.parent != ROOT / '.nsh/validation-native' or Path(os.environ['CODYNC_HOME']).resolve() != home / '.codync':
                    raise RuntimeError('attachment fixture requires its own isolated HOME')
                suffix = text.split('[Attached files — read them from these paths]', 1)
                if len(suffix) != 2:
                    raise RuntimeError('Host attachment path section missing')
                paths = re.findall(r'^- (/[^\n]+)$', suffix[1], re.MULTILINE)
                if len(paths) != 2:
                    raise RuntimeError('expected exactly two real Host attachment paths')
                received = []
                for value in paths:
                    source = Path(value).resolve(strict=True)
                    if not source.is_relative_to(home / '.codync/bots') or source.parent.parent.name != 'uploads':
                        raise RuntimeError('refusing a path outside fixture Host uploads')
                    content = source.read_bytes()
                    received.append({'path': str(source), 'id': source.parent.name, 'name': source.name,
                                     'size': len(content), 'sha256': hashlib.sha256(content).hexdigest(),
                                     'fileMediaType': mimetypes.guess_type(source.name)[0],
                                     'pngSignature': content.startswith(b'\x89PNG\r\n\x1a\n')})
                marker = attachment_markers[-1]
                message = re.findall(r'\[Codync: message ([a-f0-9-]{36})\]', text)
                record('attachment-prompt', marker=marker, pid=os.getpid(), requestId=ident,
                       userEntryId=message[-1] if message else None,
                       promptTypes=[part.get('type') for part in params.get('prompt', [])],
                       representation='Host attachment paths in ACP text prompt', files=received)
                notify(marker + '_RECEIVED')
                emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'end_turn'}})
                return
            runtime_markers = re.findall(r'NSH_RUNTIME_(?:REPLY|STOP)_[a-f0-9-]{36}', text)
            if runtime_gate and runtime_markers:
                marker = runtime_markers[-1]
                record('runtime-prompt', marker=marker, pid=os.getpid(), requestId=ident)
                for index in (1, 2):
                    notify(f'{marker}_CHUNK{index} ')
                    record('runtime-chunk', marker=marker, index=index)
                    deadline = time.monotonic() + 25
                    gate = runtime_gate / f'{marker}-{index}'
                    while not gate.exists():
                        if cancel.wait(0.02):
                            record('runtime-cancelled', marker=marker)
                            emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'cancelled'}})
                            return
                        if time.monotonic() >= deadline:
                            raise RuntimeError('Runtime acknowledgement gate timed out')
                record('runtime-final', marker=marker)
                emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'end_turn'}})
                return
            room_member = next((arg.split('=', 1)[1] for arg in sys.argv if arg.startswith('--room-member=')), None)
            if room_member:
                markers = re.findall(r'NSH_ROOM_CASE_[A-Z0-9]+', text)
                marker = markers[-1] if markers else 'NSH_ROOM_CASE_UNKNOWN'
                record('room-prompt', member=room_member, marker=marker)
                notify(f'ROOM_REPLY {room_member} {marker}')
                emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'end_turn'}})
                return
            scene = next((turn for turn in reversed(visual) if turn['prompt'] in text), None)
            if scene:
                notify(scene['reply'][:64])
                chat(scene['reply'])
                emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'end_turn'}})
                return
            markers = re.findall(r'NSH_(?:LONG|QUEUED|APPROVE|DENY|MODEL|REMOTE)[A-Z0-9_]*', text)
            marker = markers[-1] if markers else 'NSH_MODEL'
            record('prompt', marker=marker, model=session['model'], thinking=session['thinking'])
            if marker == 'NSH_REMOTE_REPLY_QUOTED':
                record('reply-note', verified='this replies to this part of' in text and 'feature snippet' in text)
            if marker == 'NSH_REMOTE_SHARED_FILES':
                for name in ('qa-image.png', 'qa-payload.bin'):
                    source=Path(session.get('cwd', '')) / name
                    fixture_home=Path(os.environ.get('NSH_QA_FEATURE_HOME', ''))
                    if not fixture_home.is_absolute() or fixture_home.parent != ROOT / '.nsh/validation-native' or not source.is_absolute() or not source.resolve().is_relative_to(fixture_home):
                        raise RuntimeError('shared-file fixture must use its own isolated ACP session cwd')
                    # The Host chooses session cwd; stage only our generated fixture bytes there.
                    if source != fixture_home / name:
                        source.write_bytes((fixture_home / name).read_bytes())
                    record('shared-fixture-input', exists=source.is_file())
                    chat(name, tool='send_file', arguments={'path': str(source), 'name': 'agent-' + name})
                emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'end_turn'}})
                return
            for index in range(24 if marker.startswith('NSH_LONG') else 2):
                if cancel.wait(0.5):
                    record('cancelled', marker=marker)
                    emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'cancelled'}})
                    return
                notify(f'NSH_STREAM_{index + 1} ')
            if marker.startswith(('NSH_APPROVE', 'NSH_DENY')):
                permission_id = 'fixture-permission-' + str(ident)
                done = threading.Event()
                response = {}
                pending[permission_id] = (done, response)
                emit({'jsonrpc': '2.0', 'id': permission_id, 'method': 'session/request_permission',
                      'params': {'sessionId': session['id'], 'toolCall': {'toolCallId': 'qa-safe-tool',
                      'title': 'NSH controlled approval (no command executes)', 'kind': 'execute',
                      'rawInput': {'command': 'fixture-only: no process is executed'}},
                      'options': [{'optionId': 'yes', 'name': '允许一次', 'kind': 'allow_once'},
                                  {'optionId': 'no', 'name': '拒绝一次', 'kind': 'reject_once'}]}})
                while not done.wait(0.1):
                    if cancel.is_set():
                        emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'cancelled'}})
                        return
                selected = response.get('result', {}).get('outcome', {}).get('optionId')
                record('permission-response', option=selected)
                reply = 'NSH_APPROVAL_ALLOWED' if selected == 'yes' else 'NSH_APPROVAL_DENIED'
            elif marker.startswith('NSH_MODEL'):
                reply = f'NSH_MODEL_OK model={session["model"]} thinking={session["thinking"]}'
            else:
                reply = marker + '_DONE'
            if not cancel.is_set():
                chat(reply)
            emit({'jsonrpc': '2.0', 'id': ident, 'result': {'stopReason': 'end_turn'}})
        except Exception as error:
            record('fixture-error', error=type(error).__name__)
            emit({'jsonrpc': '2.0', 'id': ident, 'error': {'code': -32603, 'message': 'controlled QA fixture failed'}})

    for line in sys.stdin:
        message = json.loads(line)
        method, params, ident = message.get('method'), message.get('params', {}), message.get('id')
        if not method:
            if ident in pending:
                done, response = pending.pop(ident)
                response.update(message)
                done.set()
            continue
        if method == 'initialize':
            result = {'protocolVersion': 1, 'agentCapabilities': {'loadSession': False, 'promptCapabilities': {}},
                      'agentInfo': {'name': 'controlled-qa-fixture', 'version': '1'}}
        elif method == 'session/new':
            session['servers'] = params.get('mcpServers', [])
            session['cwd'] = params.get('cwd', '')
            result = {'sessionId': session['id'], 'models': {'currentModelId': session['model'],
                      'availableModels': [{'modelId': 'qa-small', 'name': 'QA Small'}, {'modelId': 'qa-large', 'name': 'QA Large'}]},
                      'configOptions': options()}
        elif method == 'session/set_model':
            session['model'] = params['modelId']
            record('set-model', model=session['model'])
            result = {}
        elif method == 'session/set_config_option':
            session['thinking'] = params['value']
            record('set-config-option', key=params['configId'], value=params['value'])
            result = {'configOptions': options()}
        elif method == 'session/set_mode':
            result = {}
        elif method == 'session/cancel':
            cancel.set()
            continue
        elif method == 'session/prompt':
            cancel.clear()
            threading.Thread(target=prompt, args=(ident, params), daemon=True).start()
            continue
        else:
            emit({'jsonrpc': '2.0', 'id': ident, 'error': {'code': -32601, 'message': 'fixture method not implemented'}})
            continue
        if ident is not None:
            emit({'jsonrpc': '2.0', 'id': ident, 'result': result})


def run():
    home = Path(os.environ['HOME'])
    data = Path(os.environ['CODYNC_HOME'])
    assert home.is_relative_to(ROOT / '.nsh/validation-native'), 'use tools/isolated-nsh.py'
    assert data.is_relative_to(home), 'CODYNC_HOME must be isolated'
    WIRE.write_text('')
    env = os.environ.copy()
    env.update(CODYNC_CLOUD='off', NSH_QA_CONTROLLED='1')
    report = {'kind': 'controlled-acp-official-host-native-ui', 'realModel': False, 'home': str(home), 'success': False}
    process = None
    token = ''
    bot_id = None
    def api(method, body):
        request = urllib.request.Request(env['CODYNC_URL'] + '/api/' + method, data=json.dumps(body).encode(),
                    headers={'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                return json.load(response)
        except urllib.error.HTTPError as error:
            raise RuntimeError(f'{method}: {error.code} {error.read().decode()}') from None
    try:
        with (OUT / 'controlled-host.log').open('w') as log:
            process = subprocess.Popen(['/opt/homebrew/bin/codync-host', 'serve', '--bind', '127.0.0.1', '--port', env['CODYNC_PORT']], cwd=ROOT, env=env,
                                       stdout=log, stderr=log, start_new_session=True)
            deadline = time.time() + 20
            while time.time() < deadline:
                if process.poll() is not None:
                    raise RuntimeError(f'isolated Host exited ({process.returncode})')
                key = data / 'token'
                if key.exists():
                    token = key.read_text().strip()
                    try:
                        report['hello'] = api('hello', {})
                        break
                    except OSError:
                        pass
                time.sleep(0.1)
            else:
                raise RuntimeError('isolated official Host did not start')
            report['modelScope'] = 'custom backend catalog is not published by Host 2.57.2; model/Thinking verified using real Pi instead'
            workspace = home / 'workspace'
            workspace.mkdir()
            bot = api('createBot', {'name': 'NSH Controlled QA', 'backend': 'custom', 'permission': 'ask',
                      'cwd': str(workspace), 'command': shlex.join([sys.executable, str(Path(__file__).resolve()), '--agent'])})['bot']
            bot_id = bot['id']
            report['catalogProbe'] = api('agentModels', {'backend': 'custom'})
            result = subprocess.run([str(Path(env['NSH_REAL_HOME']) / '.local/bin/nsh'), 'test',
                                     'nsh-client/CoreChat.test.tsx', '--target', 'macos'], cwd=ROOT, env=env, timeout=150)
            report['nativeExitCode'] = result.returncode
            report['history'] = api('history', {'botId': bot_id, 'beforeSeq': 9223372036854775807, 'limit': 200})['entries']
            records = [json.loads(line) for line in WIRE.read_text().splitlines()]
            report['wire'] = records
            assert result.returncode == 0, 'controlled native UI test failed'
            assert any(e['event']=='cancelled' for e in records), 'missing ACP cancellation'
            choices = [e.get('option') for e in records if e['event']=='permission-response']
            assert 'yes' in choices and any(choice != 'yes' for choice in choices), 'missing approval allow/reject choices'
            report['success'] = True
    except Exception as error:
        report['error'] = str(error)
    finally:
        if bot_id:
            for method in ('stop', 'deleteBot'):
                try:
                    api(method, {'botId': bot_id})
                except Exception:
                    pass
        if process and process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()
        (OUT / 'controlled-chat-report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2))
    print(json.dumps({k: report.get(k) for k in ('kind', 'realModel', 'success', 'error', 'nativeExitCode')}, ensure_ascii=False))
    return 0 if report['success'] else 1


if __name__ == '__main__':
    if '--agent' in sys.argv:
        agent()
    else:
        sys.exit(run())
