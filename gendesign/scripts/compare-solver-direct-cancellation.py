#!/usr/bin/env python3
"""Compare early direct-process termination of Rust and MFEM research probes."""
import argparse,hashlib,json,os,platform,resource,signal,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-relaxed-load-count-2x-case.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/large-solver-resource-comparison.json'
RUST=ROOT/'target/release/examples/hex_block_probe'
MFEM=Path('/tmp/stage2-mfem-equilibrium')
LIMIT=2*1024**3

def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def cap():resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 prior=json.loads(PRIOR.read_bytes())
 if sha(CASE)!=prior['case_sha256'] or sha(MFEM)!=prior['mfem_sha256']:raise ValueError('COMPARISON_IDENTITY_MISMATCH')
 result=[]
 with tempfile.TemporaryDirectory(prefix='solver-cancel-',dir=ROOT/'.work') as d:
  tmp=Path(d);prepared=tmp/'mfem.in';subprocess.run(['python3',str(ROOT/'scripts/prepare-mfem-hex.py'),str(CASE),str(prepared)],check=True,capture_output=True,timeout=120)
  prepared_hash=sha(prepared)
  if prepared_hash!=prior['mfem_input_sha256']:raise ValueError('MFEM_INPUT_IDENTITY_MISMATCH')
  for i in range(3):
   for name in (['rust','mfem'] if i%2==0 else ['mfem','rust']):
    output=tmp/f'{name}-{i}.out';args=[RUST,CASE,output] if name=='rust' else [MFEM,prepared,output]
    with subprocess.Popen([str(x) for x in args],stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,preexec_fn=cap) as process:
     time.sleep(2)
     if process.poll() is not None:raise ValueError('EARLY_EXIT '+name)
     if output.exists():raise ValueError('OUTPUT_EXISTS_BEFORE_TERMINATION '+name)
     start=time.monotonic();process.send_signal(signal.SIGTERM)
     try: code=process.wait(timeout=10)
     except subprocess.TimeoutExpired:
      process.kill();process.wait();raise ValueError('TERMINATION_TIMEOUT '+name)
     elapsed=time.monotonic()-start
     if code!=-signal.SIGTERM or output.exists():raise ValueError('TERMINATION_RESULT_INVALID '+name)
     result.append({'run':i,'backend':name,'process_alive_before_signal':True,'return_code':code,'termination_seconds':elapsed,'output_exists':False})
 report={'status':'passed','runs':result,'case_sha256':sha(CASE),'mfem_input_sha256':prepared_hash,'previous_receipt_sha256':sha(PRIOR),'rust_prior_executable_sha256':prior['rust_sha256'],'rust_current_source_sha256':sha(ROOT/'crates/analysis/src/fem.rs'),'rust_executable_sha256':sha(RUST),'mfem_executable_sha256':sha(MFEM),'script_sha256':sha(Path(__file__)),'platform':platform.platform(),'address_space_limit_bytes':LIMIT,'signal_delay_seconds':2,'limitations':['early execution phase not observed; may include parsing or assembly','direct process only; no service fencing or process-tree containment','different executable input and output formats','current Rust binary differs from earlier timing study','one synthetic case; no production or physical qualification']}
 with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
