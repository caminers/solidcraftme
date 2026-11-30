#!/usr/bin/env python3
"""Run a read-only FieldCraft 0.7 tagged-surface probe over local MCP stdio."""
import argparse,base64,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';EXE=ROOT/'.work/fieldcraft-release/bin/fieldcraft-cli';SURFACE=ROOT/'outputs/stage1-acceptance-host/exact-export/engineering-surface.3mf'
def main():
 global OUT
 parser=argparse.ArgumentParser();parser.add_argument('--output-dir',type=Path);parser.add_argument('--section');parser.add_argument('--screenshot',action='store_true');parser.add_argument('--export-faces',action='store_true');parser.add_argument('--save-model',action='store_true');parser.add_argument('--mesh',choices=['hex','octree','tet']);parser.add_argument('--size-mm',type=float,default=2.0);a=parser.parse_args()
 if a.output_dir:
  OUT=a.output_dir.resolve();OUT.mkdir(parents=True,exist_ok=False)
 proc=subprocess.Popen([str(EXE),'mcp','--headless','--automation-read-root',str(ROOT),'--automation-write-root',str(OUT)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,bufsize=1);i=0;responses=[]
 def rpc(method,params):
  nonlocal i;i+=1;request={'jsonrpc':'2.0','id':i,'method':method,'params':params};proc.stdin.write(json.dumps(request)+'\n');proc.stdin.flush();line=proc.stdout.readline()
  if not line:raise RuntimeError('server exited: '+proc.stderr.read())
  result=json.loads(line)
  if result.get('error') or result.get('result',{}).get('isError'):raise RuntimeError(json.dumps(result))
  return result['result']
 def call(name,args):
  result=rpc('tools/call',{'name':name,'arguments':args});payload=[]
  for c in result.get('content',[]):
   if c.get('type')=='text':
    try:payload.append(json.loads(c['text']))
    except (ValueError,TypeError):payload.append(c['text'])
   elif c.get('type')=='image':(OUT/('fieldcraft-section.png' if args.get('section') else 'fieldcraft-imported.png')).write_bytes(base64.b64decode(c['data']))
  responses.append({'tool':name,'arguments':args,'payload':payload});return payload
 try:
  rpc('initialize',{'protocolVersion':'2025-06-18','capabilities':{},'clientInfo':{'name':'gendesign-stage2-probe','version':'1'}});proc.stdin.write(json.dumps({'jsonrpc':'2.0','method':'notifications/initialized'})+'\n');proc.stdin.flush()
  call('execute',{'command':'geometry.import.mesh','params':{'path':str(SURFACE)}})
  call('inspect_model',{})
  call('execute',{'command':'mesh.surface.check','params':{'surface':0}})
  if a.screenshot:call('screenshot',{'view':'iso','width':1200,'height':900})
  if a.mesh:
   command={'hex':'mesh.hex.generate','octree':'mesh.hex.octree','tet':'mesh.tet.generate'}[a.mesh]
   try:
    call('execute',{'command':command,'params':{'surface':0,'size':a.size_mm}})
    call('execute',{'command':'mesh.quality','params':{}})
    call('execute',{'command':'mesh.quality.mark','params':{'limits':{'scaled_jacobian':0.3,'edge_ratio':10}}})
    call('execute',{'command':'mesh.check.duplicates','params':{}})
    if a.section:call('screenshot',{'view':'iso','width':1200,'height':900,'section':a.section})
    if a.export_faces:
     for tag,name in [(0,'support'),(1,'load')]:
      call('execute',{'command':'model.set.create','params':{'name':name,'geometry':[{'body':'Bracket','face':str(tag)}]}})
      call('execute',{'command':'mesh.export.stl','params':{'path':str(OUT/f'fieldcraft-{name}-face.stl'),'set':name}})
    if a.save_model:call('execute',{'command':'file.save_as','params':{'path':str(OUT/'fieldcraft-bracket-octree.fieldcraft')}})
   except RuntimeError as e:responses.append({'command':command,'status':'failed','error':str(e)})
  suffix=('-'+a.mesh+('-volume-export' if a.save_model else ('-face-transfer' if a.export_faces else ''))) if a.mesh else '-surface'
  (OUT/('fieldcraft'+suffix+'-evidence.json')).write_text(json.dumps({'release':'v0.7.0','source_commit':'e9ccf10692a08ea4c6037442c6213e1f68d344b8','responses':responses},indent=2)+'\n')
 finally:
  proc.stdin.close();proc.wait(timeout=15)
if __name__=='__main__':main()
