"""Build the legacy local pair or selected standalone dual-target Runtime mods."""
from pathlib import Path
import os,shutil,sys,subprocess,json,tomllib
here=Path(__file__).resolve().parent
root=here.parents[2]
run=Path(sys.argv[1]).resolve()
assert run.parent==root/'02_build/latest/runs' and (run/'.mhgu-task').is_file()
meta={}
options = {'--sharpen':'progressive_sharpen'}
flags = sys.argv[3:]
if flags != ['--sharpen']: raise ValueError('Expected --sharpen')
names = [options[flags[0]]]
guard_file=run/'mixed/_shared/runtime_batch/mh4g.rs'
guard_file.parent.mkdir(parents=True,exist_ok=True)
shutil.copyfile(here/'mh4g.rs',guard_file)
monsters = {'monster_hide', 'monster_teleport'}
if monsters.intersection(names):
 for unit in ('monster_target.rs', 'monster_hotkeys.rs'):
  shutil.copyfile(here.parent/unit,run/'mixed/_shared'/unit)
for name in names:
 src=root/'01_plugins'/name
 version=tomllib.loads((src/'Cargo.toml').read_text('utf8'))['package']['version'].removesuffix('.0')
 out=run/'mixed'/name
 out.mkdir(parents=True,exist_ok=True)
 for f in ['.cargo','link','src']:shutil.copytree(src/f,out/f,dirs_exist_ok=True)
 for f in ['Cargo.lock','Cargo.toml','armv7a-none-eabi.json','build.rs','rust-toolchain.toml']:shutil.copy2(src/f,out/f)
 subprocess.run(['cargo-forge.exe','forge','build','--release'],cwd=out,env=dict(os.environ,CARGO_TARGET_DIR=str(out/'target'),CARGO_NET_OFFLINE='true'),check=True)
 dest=run/'mixed-inputs'/name/'romfs/nativeNX/plugins'
 dest.mkdir(exist_ok=True,parents=True)
 shutil.copyfile(out/(name+'.nro'),dest/(name+'.nro'))
 if name in monsters:
  shutil.copyfile(src/(name+'.ini'),dest/(name+'.ini'))
 meta[name]={'version':version}
(run/'mixed-inputs/sources.json').write_text(json.dumps(meta))
targets=['Windows','Android'] if flags else ['Windows']
subprocess.run([sys.executable,'-B',here/'build.py',run,sys.argv[2],*targets,'--mixed'],check=True)

