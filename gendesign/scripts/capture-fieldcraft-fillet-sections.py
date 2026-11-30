#!/usr/bin/env python3
"""Open the experimental cell in released FieldCraft and capture section evidence."""
import base64
import json
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
out = root / 'outputs/stage2-benchmarks'
model = out / 'fieldcraft-native-fillet-cell.fieldcraft'
exe = root / '.work/fieldcraft-release/bin/fieldcraft-cli'
proc = subprocess.Popen([str(exe), 'mcp', '--headless', '--automation-read-root', str(root), '--automation-write-root', str(out)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
events = []
i = 0

def rpc(method, params):
    global i
    i += 1
    proc.stdin.write(json.dumps({'jsonrpc':'2.0','id':i,'method':method,'params':params})+'\n')
    proc.stdin.flush()
    line = proc.stdout.readline()
    if not line:
        raise RuntimeError('server exited: ' + proc.stderr.read())
    data = json.loads(line)
    if data.get('error') or data.get('result', {}).get('isError'):
        raise RuntimeError(json.dumps(data))
    return data['result']

def call(name, args, image_path=None):
    result = rpc('tools/call', {'name':name,'arguments':args})
    record = {'tool':name,'arguments':args,'content':[]}
    for item in result.get('content', []):
        if item.get('type') == 'image' and image_path:
            image_path.write_bytes(base64.b64decode(item['data']))
            record['content'].append({'image':str(image_path.relative_to(root))})
        elif item.get('type') == 'text':
            record['content'].append(item['text'])
    events.append(record)

try:
    rpc('initialize', {'protocolVersion':'2025-06-18','capabilities':{},'clientInfo':{'name':'gendesign-section-probe','version':'1'}})
    proc.stdin.write(json.dumps({'jsonrpc':'2.0','method':'notifications/initialized'})+'\n')
    proc.stdin.flush()
    call('execute', {'command':'file.open','params':{'path':str(model)}})
    call('inspect_model', {})
    for axis in ('y=-45', 'z=-5'):
        call('screenshot', {'view':'iso','width':1200,'height':900,'section':axis}, out / f'fieldcraft-native-fillet-cell-{axis[0]}section.png')
finally:
    (out / 'fieldcraft-native-fillet-cell-sections.json').write_text(json.dumps({'events':events}, indent=2)+'\n')
    proc.stdin.close()
    proc.wait(timeout=15)
