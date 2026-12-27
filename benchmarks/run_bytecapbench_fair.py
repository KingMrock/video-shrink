"""Run from the checkout with py -3.11 -B benchmarks/run_bytecapbench_fair.py.
Requires the archived QA inputs, executables, Windows x64, rs and Python 3.11.
Use --verify to audit existing data. --fresh creates a new dated evidence directory.
"""
import argparse
import datetime as dt
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess as sp
import sys
import time
from fractions import Fraction

sys.dont_write_bytecode = True
from fair_windows import Job, MASK, before_load

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parent if ROOT.name == 'benchmarks' else ROOT.parents[1]
QA = REPO / 'qa'
SITE = REPO.parent / 'video-shrink-v2-site'
PUBLIC = QA / 'work_public_rc3'
DIVERSE = QA / 'multiformat_diverse'
BIN = REPO.parent / 'video-shrink/bin'
DIST = REPO / 'dist/VideoShrink.exe'
TOOLS = dict(vs=ROOT/'pinned/VideoShrink.exe', v1=SITE/'bench/v1/target/release/v1-run.exe',
             comp=PUBLIC/'official_competitors/compresso_4.3.0/compresso-cli.exe',
             hb=SITE/'qa/scratch/handbrake/HandBrakeCLI.exe', ff=BIN/'ffmpeg.exe', fp=BIN/'ffprobe.exe')
MANIFEST = REPO/'benchmarks/public_manifest.json'
BASELINES = [PUBLIC/'master_shootout.json', DIVERSE/'results.json']
CAP = 10_000_000
PRESET = 'Social 10 MB 1 Minute 540p60'
CONTRACT = dict(version=1, mediaType='video', settings=dict(
    compression=dict(mode='targetSize', targetSizeMB=10.0), metadata=dict(mode='strip')))
MP4 = ['charge_4k_dark','bbb_1080p60','tos_liveaction_1080p','wingit_1080p']
EXTRA = ['mkv','mov','webm']
H, E, C, A, V = 'vs_v2_gpu_h264','vs_v2_gpu_hevc','vs_v2_cpu_h264','vs_v2_cpu_av1','vs_v1_gpu'
G, B, S, M, X, N = 'compresso_gpu','compresso_cpu','hb_social','hb_manual','ffmpeg_2pass','ffmpeg_nvenc'
LABEL = {H:'VS GPU H.264', E:'VS GPU H.265', C:'VS CPU H.264', A:'VS CPU AV1', V:'VS 1.0.1 GPU adapter',
         G:'CompressO GPU', B:'CompressO CPU', S:'HandBrake Social', M:'HandBrake manual',
         X:'FFmpeg x264 2-pass', N:'FFmpeg NVENC'}
RS = ['rs','run','--priority','high','--cpu','4','--gpu','2G','--ram','5G',
      '--purpose','ByteCapBench 4-thread kernel-symmetric fair run','--']
THREAD_ARG = re.compile(r'(?i)(?:^|[\s=:,])(?:--cpu-threads|-threads(?::[\w:]+)?|threads\s*=)(?:\b|$)')
MODEL = 'vmaf_v0.6.1'


def need(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def stamp():
    return dt.datetime.now(dt.timezone.utc).isoformat()


def sha(path):
    with open(path, 'rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def read(path):
    return json.loads(Path(path).read_text(encoding='utf-8'))


def write(path, data):
    tmp = path.with_suffix('.tmp')
    tmp.write_text(json.dumps(data, indent=2, allow_nan=False)+'\n', encoding='utf-8')
    tmp.replace(path)


def check_flags(cmd):
    need(not any(THREAD_ARG.search(x) for x in cmd), f'Thread override in {cmd}')


def environment(folder):
    # Pass a small explicit common environment. No private shell variables or tokens.
    names = ('SYSTEMROOT WINDIR SYSTEMDRIVE COMSPEC PATHEXT PROGRAMDATA PROGRAMFILES '
             'PROGRAMFILES(X86) PROGRAMW6432 COMMONPROGRAMFILES COMMONPROGRAMFILES(X86) '
             'COMMONPROGRAMW6432 PROCESSOR_ARCHITECTURE PROCESSOR_IDENTIFIER PROCESSOR_LEVEL '
             'PROCESSOR_REVISION NUMBER_OF_PROCESSORS OS USERNAME COMPUTERNAME PUBLIC '
             'RSUP_CPU RSUP_CPU_JOBS RSUP_LEASE_ID OMP_NUM_THREADS MKL_NUM_THREADS '
             'OPENBLAS_NUM_THREADS NUMEXPR_NUM_THREADS').split()
    env = {k:os.environ[k] for k in names if k in os.environ}
    home = folder/'temp'
    dirs = dict(USERPROFILE=home, HOME=home, LOCALAPPDATA=home/'AppData/Local',
                APPDATA=home/'AppData/Roaming', CUDA_CACHE_PATH=home/'cuda',
                TEMP=home, TMP=home, WEBVIEW2_USER_DATA_FOLDER=home/'wv')
    for p in [*dirs.values(), *(home/x for x in ['Desktop','Documents','Downloads','Pictures','Videos'])]:
        p.mkdir(exist_ok=True, parents=True)
    windows = Path(env['SYSTEMROOT'])
    env.update({k:str(v) for k,v in dirs.items()})
    env['PATH'] = os.pathsep.join(map(str,[BIN,windows/'System32',windows,windows/'System32/Wbem']))
    return env


def run(cmd, env, folder, name):
    cmd = list(map(str,cmd))
    check_flags(cmd)
    p = sp.run(cmd, env=env, cwd=folder, capture_output=True, stdin=sp.DEVNULL,
               creationflags=sp.CREATE_NO_WINDOW)
    write(folder/(name+'.json'), dict(cmd=cmd, rc=p.returncode, stdout=p.stdout.decode(errors='replace'),
                                      stderr=p.stderr.decode(errors='replace')))
    need(p.returncode == 0, f'{name} failed: {p.stderr[-500:]}')
    return p.stdout, p.stderr


def stage_compresso(env):
    bundle = read(TOOLS['comp'].parent/'tool-bundle/manifest.json')
    rel = Path('com.compresso.app/tools') / bundle['target'] / bundle['sha256']
    old, new = Path(os.environ['LOCALAPPDATA'])/rel, Path(env['LOCALAPPDATA'])/rel
    new.mkdir(exist_ok=True, parents=True)
    for entry in bundle['files']:
        name = entry['name']
        need(Path(name).name == name and sha(old/name) == entry['sha256'], name)
        if not (new/name).exists():
            shutil.copyfile(old/name, new/name)
        need(sha(new/name) == entry['sha256'], name)
    shutil.copyfile(old/'ready.json', new/'ready.json')
    return bundle


def probe(path, env, folder, name):
    out, _ = run([TOOLS['fp'],'-v','error','-show_format','-show_streams','-of','json',path],
                 env, folder, name)
    data = json.loads(out)
    f = data['format']
    v = next(t for t in data['streams'] if t['codec_type']=='video')
    a = next((t for t in data['streams'] if t['codec_type']=='audio'), {})
    tags = json.dumps([t.get('tags',{}) for t in [f,*data['streams']]]).lower()
    raw = path.read_bytes()
    need(len(raw) == int(f['size']), str(path))
    return dict(path=str(path), sha256=hashlib.sha256(raw).hexdigest(), bytes=len(raw),
                width=v['width'], height=v['height'], fps=v['avg_frame_rate'],
                color_space=v.get('color_space') or 'unknown',
                video_codec=v['codec_name'], duration=float(f['duration']), frames=v.get('nb_frames'),
                start=v.get('start_time'), audio_codec=a.get('codec_name'), audio_channels=a.get('channels'),
                gps=bool(b'+48.8577' in raw or '+48.8577' in tags or 'location' in tags or 'iso6709' in tags),
                comment=b'VSqa-public-metadata-6721' in raw)


def preflight(folder, env, job):
    prior = read(DIVERSE/'identity.json')
    expected = dict(prior['hashes'], **{'v1-run.exe':'c901530ed0408745104d7606d90e8138e24a390c02bbff0ba84e837690daec51'})
    if not TOOLS['vs'].exists():
        TOOLS['vs'].parent.mkdir(exist_ok=True)
        shutil.copyfile(DIST, TOOLS['vs'])
    checks = [*TOOLS.values(), MANIFEST, TOOLS['comp'].with_name('compressO.exe')]
    for path in checks:
        need(sha(path)==expected[path.name], f'Identity mismatch: {path}')
    versions = {'vs':'2.0.0, archived a801bdd dist copy','v1':'1.0.1 headless adapter'}
    for key, arg, match in [('comp','--version','4.3.0'),('hb','--version','1.12.0'),
                            ('ff','-version','ffmpeg version'),('fp','-version','ffprobe version'),
                            ('comp','--help','--cpu-threads'),('hb','--preset-list',PRESET),
                            ('ff','-filters','libvmaf')]:
        out, err = run([TOOLS[key],arg],env,folder,key+arg)
        line = next(s.strip() for s in (out+err).decode(errors='replace').splitlines() if match in s)
        if 'version' in arg:
            versions[key] = line
    gpu, _ = run(['nvidia-smi','--query-gpu=name,driver_version','--format=csv,noheader'],env,folder,'gpu')
    profile = """import ctypes,os
buf=ctypes.create_unicode_buffer(4096)
for c,k in [(26,'APPDATA'),(28,'LOCALAPPDATA')]:
    assert ctypes.windll.shell32.SHGetFolderPathW(None,c,None,0,buf)==0
    assert os.path.samefile(buf.value,os.environ[k]),buf.value
"""
    run([sys.executable,'-B','-c',profile],env,folder,'profile')
    bundle = stage_compresso(env)
    files = [*checks,*BIN.glob('*.dll'),*BASELINES]
    clips = {}
    manifest = {c['id']:c for c in read(MANIFEST)['clips']}
    for cid in MP4+EXTRA:
        if cid in MP4:
            path = PUBLIC/'inputs'/(cid+'.mp4')
            meta = read(path.with_suffix('.json'))
            need(manifest[cid]['cap_bytes']==CAP, cid)
        else:
            meta = read(DIVERSE/f'input_{cid}.json')
            path = DIVERSE/meta['file']
        info = probe(path,env,folder,'input_'+cid)
        need(info['sha256']==meta['sha256'] and info['bytes']==meta['bytes']>CAP, cid)
        need(info['gps'] and info['audio_codec'] and abs(info['duration']-meta['duration'])<.001, cid)
        info.update(id=cid, part='A' if cid in MP4 else 'B', source=manifest[cid] if cid in MP4 else meta['manifest'])
        clips[cid] = info
    return dict(started=stamp(), lease=env['RSUP_LEASE_ID'], rs=RS, job=job.info, env=env, versions=versions,
                cap_bytes=CAP, gpu=gpu.decode().strip(), sha256={str(p):sha(p) for p in files},
                original_dist=str(DIST), dist_at_start=sha(DIST) if DIST.exists() else None,
                archived_commit=prior['commit'], compresso_bundle=bundle, clips=clips, contract=CONTRACT,
                scripts={p.name:sha(p) for p in [Path(__file__), ROOT/'fair_windows.py']})


def commands(method, clip, folder):
    src, dest = clip['path'], str(folder/'out.mp4')
    total = CAP * .008 / round(clip['duration'],3)
    vb = str(max(100,int((total-128)*.96)))+'k'
    if method in [H,E,C,A]:
        return [[TOOLS['vs'],'--bench',src,dest,str(CAP),'--codec',
                 {H:'h264',E:'h265',C:'h264',A:'av1'}[method]]+(['--gpu'] if method in [H,E] else [])]
    if method == V:
        return [[TOOLS['v1'],TOOLS['ff'],TOOLS['fp'],src,str(CAP),dest,'gpu']]
    if method in [G,B]:
        return [[TOOLS['comp'],src,'--contract='+str(folder/'contract.json'),'--output='+dest,
                 f'--hardware-acceleration={int(method==G)}',f'--reach-target-sizes-without-acceleration={int(method==B)}',
                 '--skip-larger-outputs=0','--json']]
    hb = [TOOLS['hb'],'-i',src,'-o',dest]
    if method == S:
        return [hb+['-Z',PRESET]]
    if method == M:
        return [hb+['-f','av_mp4','--optimize','--disable-hw-decoding','--crop-mode','none',
                    '-e','x264','--encoder-preset','slow','--encoder-profile','high','--multi-pass',
                    '-b',str(max(100,int((total-160)*.95))),'-E','av_aac','-B','160','--mixdown','stereo',
                    '--no-comb-detect','--no-decomb','--no-deinterlace']]
    ff = [TOOLS['ff'],'-hide_banner','-nostdin','-y','-v','error']
    video = ['-i',src,'-map','0:v:0','-c:v']
    audio = ['-map','0:a:0?','-c:a','aac','-b:a','128k','-movflags','+faststart',dest]
    if method == N:
        return [ff+['-hwaccel','cuda']+video+['h264_nvenc','-b:v',vb]+audio]
    need(method==X, method)
    common = ff+video+['libx264','-preset','medium','-b:v',vb,'-passlogfile','ff2p','-pass']
    return [common+['1','-an','-f','null','NUL'], common+['2']+audio]


def score_cmd(clip, folder, *, legacy=False):
    fps = 10 if clip['duration']<=35 else 4
    # An untagged HD source can otherwise trigger a one-sided BT.601 conversion
    # when only the encoded file carries a matrix tag. Label both before scaling.
    tags = ''
    if not legacy and clip.get('color_space') in (None, '', 'unknown', 'unspecified'):
        tags = 'setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709,'
    filters = (f"{tags}setpts=PTS-STARTPTS,fps={fps}:round=near,scale={clip['width']}:{clip['height']}"
               ":flags=lanczos,format=yuv420p,setsar=1")
    graph = (f'[0:v]{filters}[d];[1:v]{filters}[r];'
             f'[d][r]libvmaf=log_fmt=json:log_path=vmaf.json:model=version={MODEL}[q]')
    return [str(TOOLS['ff']),'-hide_banner','-nostdin','-nostats','-i',str(folder/'out.mp4'),
            '-i',clip['path'],'-filter_complex',graph,'-map','[q]','-f','null','NUL'],fps


def metrics(data):
    vals = sorted(frame['metrics']['vmaf'] for frame in data['frames'])
    k = (len(vals)-1)*.1
    i = math.floor(k)
    return dict(scored_frames=len(vals), vmaf=statistics.fmean(vals),
                p10_vmaf=vals[i]+(vals[math.ceil(k)]-vals[i])*(k-i))


def measure(job, env, clip, method, folder):
    folder.mkdir()
    if method in [G,B]:
        write(folder/'contract.json', CONTRACT)
    cmds = [list(map(str,x)) for x in commands(method,clip,folder)]
    for cmd in cmds:
        check_flags(cmd)
    job.settle()
    row = dict(clip=clip['id'], method=method, label=LABEL[method], source_sha256=clip['sha256'],
               lease=env['RSUP_LEASE_ID'], env_ref='sessions/'+env['RSUP_LEASE_ID']+'/env',
               affinity=hex(MASK), host_cpu_before_pct=before_load(), started=stamp(), calls=[])
    for n,cmd in enumerate(cmds,1):
        call = job.timed(cmd,folder,env,n)
        row['calls'].append(call)
        if call['rc']:
            break
    row['finished'] = stamp()
    row['wall_ns'] = row['calls'][-1]['end_ns'] - row['calls'][0]['start_ns']
    row['seconds'] = row['wall_ns']/1e9
    row['host_cpu_during_pct'] = sum(x['host_cpu_pct']*x['wall_ns'] for x in row['calls'])/sum(x['wall_ns'] for x in row['calls'])
    write(folder/'timing.json', row)
    row['wait_for_exit_s'] = job.settle()
    try:
        need(not any(x['rc'] for x in row['calls']), 'Nonzero encode exit. See encode stderr.')
        out = folder/'out.mp4'
        if method in [G,B,H,E,C,A,V]:
            lines = (folder/'encode1.stdout').read_text(encoding='utf-8',errors='replace').strip()
            try:
                row['binary_json'] = json.loads(lines if method in [G,B] else lines.splitlines()[-1])
            except (ValueError, IndexError):
                row['receipt_warning'] = 'No machine-readable receipt'
        result = probe(out,env,folder,'ffprobe')
        row.update(output=result, bytes=result['bytes'], cap_pass=result['bytes']<=CAP, gps_leak=result['gps'],
                   gps_stripped=not result['gps'], audio=bool(result['audio_codec']))
        write(folder/'encoded.json',row)
        cmd,fps = score_cmd(clip,folder)
        run(cmd,env,folder,'score')
        row.update(sample_fps=fps, model=MODEL, **metrics(read(folder/'vmaf.json')))
    except Exception as exc:
        row['error'] = str(exc)
    write(folder/'row.json',row)
    return row


def schedule():
    # Keep GPU comparisons adjacent, rotate first tool by clip, then perform CPU work.
    for i,cid in enumerate(MP4+EXTRA):
        block = [H,N,G,E]+([V] if cid in MP4 else [])
        k = i%len(block)
        for method in block[k:]+block[:k]:
            yield cid,method
    for i,cid in enumerate(MP4+EXTRA):
        block = [S,X]
        k = i%len(block)
        for method in block[k:]+block[:k]:
            yield cid,method
    for cid in [MP4[0],MP4[2]]:
        yield cid,A
    for cid in [MP4[2],MP4[3],MP4[0],MP4[1]]:
        for method in [B,M]:
            yield cid,method
    for cid in MP4:
        yield cid,C
    for cid in [MP4[3],MP4[1]]:
        yield cid,A


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--verify',action='store_true')
    parser.add_argument('--fresh',action='store_true')
    parser.add_argument('--subdir',default='')
    args = parser.parse_args()
    if args.fresh:
        args.subdir = dt.datetime.now().strftime('run_%Y%m%d_%H%M%S')
    need(not args.subdir or re.fullmatch('run_[0-9_]+',args.subdir), 'Invalid folder')
    folder = ROOT/args.subdir
    folder.mkdir(exist_ok=True)
    if args.verify:
        from fair_report import verify_and_report
        verify_and_report(folder)
        return
    if not os.environ.get('RSUP_LEASE_ID'):
        command = [*RS,sys.executable,'-B','-u',str(Path(__file__).resolve()),'--subdir',args.subdir] if args.subdir else [
            *RS,sys.executable,'-B','-u',str(Path(__file__).resolve())]
        print(sp.list2cmdline(command),flush=True)
        command[0] = shutil.which('rs') or 'rs.cmd'
        sys.exit(sp.call(command,cwd=folder))
    need(os.environ['RSUP_CPU']=='4','Use the 4-CPU rs launcher')
    job = Job()
    env = environment(folder)
    lease = env['RSUP_LEASE_ID']
    header = folder/'sessions'/lease
    header.mkdir(parents=True)
    state = preflight(header,env,job)
    write(header/'session.json',state)
    result = dict(cap_bytes=CAP, clips=state['clips'], methods=LABEL, sessions={}, rows=[])
    for entry in (folder/'sessions').glob('*/session.json'):
        info = read(entry)
        need(info['clips']==state['clips'] and info['sha256']==state['sha256'],'Inputs or tools changed')
        result['sessions'][info['lease']] = info
    for i,(cid,method) in enumerate(schedule(),1):
        key = cid+'__'+method
        cell = folder/key
        if not (cell/'row.json').exists() and (folder/'finish_after_cell').exists():
            break
        if (cell/'row.json').exists():
            row = read(cell/'row.json')
        else:
            print(stamp(),i,key,'start',flush=True)
            row = measure(job,env,state['clips'][cid],method,cell)
        result['rows'].append(row)
        write(folder/'results.json',result)
        if i in (32,46,48,56):
            from fair_report import verify_and_report
            verify_and_report(folder,complete=False)
        print(stamp(),i,key, row['seconds'],row.get('bytes'),row.get('vmaf'),row.get('error',''),flush=True)
    from fair_report import verify_and_report
    verify_and_report(folder,complete=len(result['rows'])==len(list(schedule())))


if __name__ == '__main__':
    main()
