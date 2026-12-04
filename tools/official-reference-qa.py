#!/usr/bin/env python3
"""Capture the READ-ONLY official desktop demo's own Scout story in light mode.

NOT a paired comparison: the prebuilt 2.56 renderer refuses the installed 2.57
Host's >=2.57 client requirement. That failed attempt is recorded separately.
This helper neither spoofs that version nor reads a Host token/browser profile.
Run through tools/isolated-nsh.py. A bounded non-persistent WebKit view renders
unmodified official assets; only test selection and official light tokens change.
"""
import functools
import http.server
import json
import os
from pathlib import Path
import subprocess
import threading

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / '.nsh/validation-visual'
PUBLIC = ROOT / 'official-electron/web/public'


def main():
    home, data = Path(os.environ['HOME']), Path(os.environ['CODYNC_HOME'])
    assert home.is_relative_to(ROOT / '.nsh/validation-native') and data.is_relative_to(home)
    OUT.mkdir(parents=True, exist_ok=True)
    report = {'success': False, 'source': str(PUBLIC / 'demo/desktop.html'),
              'sourceVersion': json.loads((ROOT / 'official-electron/apps/desktop/package.json').read_text())['version'],
              'viewport': [1200, 800], 'theme': 'official light tokens', 'sameIsolatedHost': False,
              'fixture': True, 'realModel': False, 'paired': False, 'mode': 'official Scout story; different conversation',
              'engine': 'WKWebView, non-persistent; NOT packaged Electron', 'persistent': False,
              'ardiaUnavailable': 'isolated HOME has no Ardia profile (verified unsafe_path); not retrying or borrowing the real profile'}
    class Handler(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *_args):
            pass
    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Handler, directory=str(PUBLIC)))
    server.daemon_threads = True
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        theme = (ROOT / 'official-electron/apps/desktop/src/renderer/styles/theme.css').read_text()
        light = theme[theme.index(':root {'):theme.index('}', theme.index(':root {')) + 1]
        init = '''(()=>{const media=window.matchMedia.bind(window);Object.defineProperty(window,'matchMedia',{configurable:true,get(){return media},set(_value){}});addEventListener('DOMContentLoaded',()=>{const style=document.createElement('style');style.textContent=LIGHT;document.head.append(style)})})()'''.replace('LIGHT', json.dumps(light))
        script = OUT / 'official-test-bridge.js'
        script.write_text(init)
        source = ROOT / 'tools/official-reference.swift'
        binary = OUT / 'official-reference-renderer'
        if not binary.exists() or binary.stat().st_mtime < source.stat().st_mtime:
            build = subprocess.run(['xcrun', 'swiftc', str(source), '-o', str(binary), '-module-cache-path', str(home / 'swift-modules')], cwd=ROOT, capture_output=True, text=True, timeout=75)
            (OUT / 'webkit-build.log').write_text(build.stdout + build.stderr)
            if build.returncode:
                raise RuntimeError('reference build failed; see webkit-build.log')
        evidence = OUT / 'webkit-reference.json'
        evidence.write_text('{"success":false,"pending":true}\n')
        env = os.environ.copy()
        env.update(NSH_REFERENCE_URL=f'http://127.0.0.1:{server.server_port}/demo/desktop.html', NSH_REFERENCE_INIT=str(script), NSH_REFERENCE_OUTPUT=str(OUT))
        result = subprocess.run([str(binary)], cwd=ROOT, env=env, capture_output=True, text=True, timeout=45)
        (OUT / 'webkit-runtime.log').write_text(result.stdout + result.stderr)
        if result.returncode or not json.loads(evidence.read_text()).get('success'):
            raise RuntimeError('reference failed; see webkit-reference.json and official-dom.json')
        dom = json.loads((OUT / 'official-dom.json').read_text())
        assert dom['selectedBot'] == 'Scout' and 'weeklyTotals' in dom['chat']
        report['selectedBot'] = dom['selectedBot']
        report['selectionAndChatVerified'] = True
        report['success'] = True
    except Exception as error:
        report['error'] = str(error)
    finally:
        server.shutdown()
        server.server_close()
        report['httpStopped'] = True
        (OUT / 'official-story-reference.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
        print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report['success'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
