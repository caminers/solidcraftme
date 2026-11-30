#!/usr/bin/env python3
"""Research-only bounded-memory FieldCraft solve; synthetic material, unqualified mesh."""
import hashlib,json,subprocess,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';EXE=ROOT/'.work/fieldcraft-release/bin/fieldcraft-cli'; MODEL=OUT/'fieldcraft-bracket-octree.fieldcraft'
def main():
 started=time.monotonic();p=subprocess.Popen([str(EXE),'mcp','--headless','--automation-read-root',str(ROOT),'--automation-write-root',str(OUT)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,bufsize=1); seq=0;events=[]
 def rpc(method,params):
  nonlocal seq;seq+=1;p.stdin.write(json.dumps({'jsonrpc':'2.0','id':seq,'method':method,'params':params})+'\n');p.stdin.flush();line=p.stdout.readline()
  if not line:raise RuntimeError('server exited: '+p.stderr.read())
  obj=json.loads(line)
  if obj.get('error') or obj.get('result',{}).get('isError'):raise RuntimeError(json.dumps(obj))
  return obj['result']
 def execute(command,params):
  res=rpc('tools/call',{'name':'execute','arguments':{'command':command,'params':params}}); payload=[]
  for c in res.get('content',[]):
   if c.get('type')=='text':
    try:payload.append(json.loads(c['text']))
    except ValueError:payload.append(c['text'])
  events.append({'command':command,'params':params,'payload':payload})
 try:
  rpc('initialize',{'protocolVersion':'2025-06-18','capabilities':{},'clientInfo':{'name':'gendesign-stage2-solver-probe','version':'1'}});p.stdin.write(json.dumps({'jsonrpc':'2.0','method':'notifications/initialized'})+'\n');p.stdin.flush()
  execute('file.open',{'path':str(MODEL)})
  execute('model.units',{'system':'mm-t-s-N-MPa'})
  execute('model.set.create',{'name':'all','geometry':[{'body':'Bracket'}]})
  execute('model.material.create',{'name':'synthetic','elastic':{'type':'engineering_constants','young':[3000,2700,1800],'poisson':[0.2,1/6,0.15],'shear':[1000,700,700]}})
  execute('model.section.create',{'name':'solid','set':'all','material':'synthetic','kind':{'type':'solid'},'formulation':{'integration':'full'}})
  execute('model.boundary_condition.create',{'name':'fixed','type':'fixed','target':{'set':'support'}})
  execute('model.load.create',{'name':'load_force','type':'force','target':{'set':'load'},'vector':[0,-10,0],'distribution':'total'})
  execute('model.step.create',{'name':'case','procedure':{'type':'static'},'boundary_conditions':['fixed'],'loads':['load_force']})
  try:execute('solve.static',{'step':'case','max_factor_entries':5000000,'threads':2})
  except RuntimeError as e:events.append({'command':'solve.static','status':'failed','error':str(e)})
  (OUT/'fieldcraft-solver-probe.json').write_text(json.dumps({'fixture':'unqualified_captured_bracket_synthetic','release':'v0.7.0','executable_sha256':hashlib.sha256(EXE.read_bytes()).hexdigest(),'model_sha256':hashlib.sha256(MODEL.read_bytes()).hexdigest(),'units':'mm-t-s-N-MPa','factor_cap_entries':5000000,'elapsed_seconds':time.monotonic()-started,'events':events},indent=2)+'\n')
 finally:
  p.stdin.close();p.wait(timeout=15)
if __name__=='__main__':main()
