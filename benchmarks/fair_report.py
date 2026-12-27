"""Audit the recorded evidence independently of the timed loop and render the report."""
from collections import Counter
from decimal import Decimal
import hashlib
import json
from pathlib import Path
import re
import statistics
import struct
import subprocess as sp
from run_bytecapbench_fair import (
    H,E,C,A,V,G,B,S,M,X,N, MP4, EXTRA, LABEL, MODEL, BASELINES, CAP,
    ROOT, REPO, SITE, TOOLS, CONTRACT, MASK, RS, read, write, sha, need, check_flags,
    schedule, commands, score_cmd, metrics
)

SHORT = dict(zip(MP4+EXTRA,['Charge','Bunny','Tears','WING IT!','Charge MKV','Bunny MOV','UI WebM']))
PARTS = [('A', MP4, list(LABEL)),('B', EXTRA, [H,E,G,S,X,N])]
HIST = {G:'CompressO maximum',B:'CompressO maximum',M:'x264 encoder',X:'input decoder'}
METHODS = {H:'VS H.264',E:'VS H.265',C:'VS CPU x264',A:'VS CPU AV1',V:'v1 GPU',
           G:'CompressO GPU',B:'CompressO CPU',S:'HB Social',M:'HB manual',X:'FF x264',N:'FF NVENC'}


def previous():
    return {(r['clip'],r['method']):r for path in BASELINES for r in read(path)['rows']}


def normalized(cmd, clip, old=False):
    """Allow only documented path differences and removal of the archived options."""
    result = []
    it = iter(cmd)
    for t in it:
        if old and t in ('-threads','-x'):
            need(next(it) in ['2','3','threads=2','threads=3'],t)
            continue
        if old and re.fullmatch('--cpu-threads=[23]',t):
            continue
        if t.startswith(('--output=','--contract=')):
            opt, path = t.split('=',1)
            t = opt+'='+Path(path).name
        elif Path(t).name in [Path(clip['path']).name,'out.mp4'] or t.lower().endswith('.exe'):
            t = Path(t).name
        result.append(t)
    return result


def compare(clip, method, old, r):
    need(old['source_sha256']==r['source_sha256']==clip['sha256'], 'Different source')
    need([normalized(x['cmd'],clip,True) for x in old['calls']]==
         [normalized(x['cmd'],clip) for x in r['calls']], 'Recipe changed '+clip['id']+' '+method)
    limit = 3 if clip['part']=='A' else 2
    for call in old['calls']:
        cmd = call['cmd']
        if method==X:
            need(cmd.index('-threads')<cmd.index('-i') and cmd[cmd.index('-threads')+1]==str(limit),cmd)
        elif method==M:
            need(cmd[cmd.index('-x')+1]==f'threads={limit}',cmd)
        elif method in [G,B]:
            need(f'--cpu-threads={limit}' in cmd,cmd)
        else:
            check_flags(cmd)
    before = Decimal(str(old['seconds']))
    after = Decimal(r['wall_ns'])/10**9
    return dict(clip=clip['id'], method=method, prior_limit=limit if method in HIST else None,
                scope=HIST.get(method,'no explicit limit'), before_s=float(before), after_s=float(after),
                delta_s=float(after-before), ratio_old_over_new=float(before/after),
                delta_pct=float(100*(after/before-1)), same_bytes=old['bytes']==r['bytes'],
                prior_vmaf=old['vmaf'], prior_p10=old['p10_vmaf'])


def probe_check(cell, row):
    out = cell/'out.mp4'
    rec = read(cell/'ffprobe.json')
    doc = json.loads(rec['stdout'])
    f = doc['format']
    video = next(t for t in doc['streams'] if t['codec_type']=='video')
    audio = next((t for t in doc['streams'] if t['codec_type']=='audio'),{})
    tags = json.dumps([t.get('tags',{}) for t in [f,*doc['streams']]]).lower()
    raw = out.read_bytes()
    gps = b'+48.8577' in raw or '+48.8577' in tags or 'location' in tags or 'iso6709' in tags
    # Remuxing can convert ISO 6709 text into an MP4 loci atom with 16.16 coordinates.
    # Decode the marker independently of ffprobe to avoid relying on an ASCII search.
    coords = [struct.unpack_from('>ii',raw,m.start()+12)
              for m in re.finditer(rb'loci\x00\x00\x00\x00..\x00\x00',raw,re.S) if m.start()+20<=len(raw)]
    numeric = any(abs(lon/65536-2.295)<.00002 and abs(lat/65536-48.8577)<.00002 for lon,lat in coords)
    need((numeric or b'+48.8577' in raw)==gps, f'GPS tag and byte evidence differ for {out}')
    result = row['output']
    check_flags(rec['cmd'])
    need(rec['rc']==0 and rec['cmd'][-1]==str(out) and rec['cmd'][0]==str(TOOLS['fp']), 'Probe failed')
    need(result['sha256']==hashlib.sha256(raw).hexdigest(), out)
    need(row['bytes']==result['bytes']==len(raw)==int(f['size']) and row['cap_pass']==(len(raw)<=CAP), out)
    need(gps==row['gps_leak']==result['gps'] and row['gps_stripped']!=gps, out)
    need(video['codec_name']==result['video_codec'] and video['width']==result['width'] and
         video['height']==result['height'] and video['avg_frame_rate']==result['fps'], out)
    need(row['audio']==bool(audio) and audio.get('channels')==result['audio_channels'],out)


def compresso_receipt(folder, row):
    logdir = folder/'temp/AppData/Local/com.compresso.app/logs'
    job = row['binary_json']['jobId']
    for path in logdir.glob('CompressO*.log'):
        log = path.read_text(encoding='utf-8',errors='replace')
        if f'job {job},' not in log:
            continue
        log = log[log.index(f'job {job},'):]
        log = log.split(f'Completed job {job}:',1)[0].split('App exiting normally',1)[0]
        setup = log.splitlines()[0]
        need('cpuThreads=None' in setup, 'CompressO override in '+str(path))
        attempts = re.findall(r'target size 10000000 bytes: (\d+) bytes at (?:(\d+) kbit/s)?([^\n]*)',log)
        invocations = []
        for line in log.splitlines():
            if '[ffmpeg] final command' in line or '[ffmpeg] on the graphics card (' in line:
                cmd = json.loads(line[line.index('["-'):])
                check_flags(cmd)
                invocations.append(cmd)
        need(all(row['clip'] in cmd[cmd.index('-i')+1] or Path(cmd[cmd.index('-i')+1]).suffix=='.'+row['clip']
                 for cmd in invocations if '-i' in cmd), 'Mismatched CompressO log')
        return dict(log=str(path.relative_to(folder)),job=job,thread_selection='None',
                    gpu_requested=row['method']==G,commands=invocations,
                    graphics_card_logged='on the graphics card (h264_nvenc)' in log,
                    attempts=[dict(bytes=int(sz),kbps=int(rate) if rate else None,detail=extra.strip()) for sz,rate,extra in attempts])
    return None


def audit(folder, data, complete=True):
    history, comparisons, seen = previous(), [], Counter()
    warnings, errors, payload, samples = [], [], set(), 0
    plan = list(schedule())
    keys = [(r['clip'],r['method']) for r in data['rows']]
    need(len(plan)==len(set(plan))==62, 'Incorrect planned matrix')
    need(keys==(plan if complete else plan[:len(keys)]), 'Matrix incomplete or out of order')
    envs, detailed = [], []
    for lease, info in data['sessions'].items():
        need(read(folder/'sessions'/lease/'session.json')==info,'Session metadata changed')
        need(info['job']['flags']==16 and info['job']['affinity']==hex(MASK) and info['rs']==RS,lease)
        env = info['env']
        need(env['RSUP_CPU']=='4' and env['RSUP_LEASE_ID']==lease, lease)
        need(all(env[k]=='4' for k in ('OMP_NUM_THREADS','MKL_NUM_THREADS','OPENBLAS_NUM_THREADS',
                                        'NUMEXPR_NUM_THREADS')), 'Unexpected environment')
        envs.append({k:v for k,v in env.items() if k not in ('RSUP_LEASE_ID','RSUP_CPU_JOBS')})
        need(info['clips']==data['clips'] and info['cap_bytes']==data['cap_bytes']==CAP,lease)
        if complete:
            for path, digest in info['sha256'].items():
                need(sha(path)==digest, 'File changed '+path)
        for file,digest in info['scripts'].items():
            if sha(ROOT/file)!=digest:
                warnings.append(f'{file} differs from the execution-time hash for {lease}.')
    need(all(e==envs[0] for e in envs), 'Unequal environments')
    for cid, source in data['clips'].items():
        need(source['bytes']>CAP and source['gps'] and source['audio_codec'],cid)
        if complete:
            need(sha(source['path'])==source['sha256'],cid)
    last, n_calls, members, masks, defaults = 0, 0, 0, set(), []
    for row in data['rows']:
        cid, method = row['clip'],row['method']
        key = cid+'__'+method
        cell = folder/key
        clip = data['clips'][cid]
        need(row==read(cell/'row.json'), 'Row changed '+key)
        timing = read(cell/'timing.json')
        need(all(row[k]==v for k,v in timing.items()),'Timing changed '+key)
        need(row['lease'] in data['sessions'] and row['env_ref']=='sessions/'+row['lease']+'/env',key)
        need(row['affinity']==hex(MASK) and clip['sha256']==row['source_sha256'],key)
        need(0<=row['host_cpu_before_pct']<=100 and 0<=row['host_cpu_during_pct']<=100, key)
        cmds = [list(map(str,c)) for c in commands(method,clip,cell)]
        need(len(row['calls'])==len(cmds) or 'error' in row,key)
        for call,cmd in zip(row['calls'],cmds):
            check_flags(call['cmd'])
            need(call['cmd']==cmd and call['command_line']==sp.list2cmdline(cmd),key)
            need(call['start_ns']>=last and call['end_ns']-call['start_ns']==call['wall_ns']>0,key)
            need(call['seconds']==call['wall_ns']/1e9 and call['cwd']==str(cell),key)
            last = call['end_ns']
            need(call['host_cpu_samples_ns_pct'] and 0<=call['host_cpu_pct']<=100,key)
            samples += len(call['host_cpu_samples_ns_pct'])
            n_calls += 1
            procs = call['processes']
            root = procs.get(str(call['pid']),{})
            need(root.get('exe','').lower()==cmd[0].lower(),f'{key} missing root mask')
            need(bool(procs),key)
            for proc in procs.values():
                seen[Path(proc['exe']).name.lower()] += 1
                masks.update(proc['masks'])
                members += 1
            need(masks=={hex(MASK)}, f'Unexpected masks for {key} {masks}')
            if method in [G,B,H,E,V,C,A] and not any('ffmpeg' in Path(p['exe']).name.lower() for p in procs.values()):
                warnings.append(f'{key} had no sampled FFmpeg descendant.')
        need(row['wall_ns']==last-row['calls'][0]['start_ns'] and row['seconds']==row['wall_ns']/1e9,key)
        if 'error' in row:
            errors.append(dict(cell=key,reason=row['error']))
            continue
        need(all(x['rc']==0 for x in row['calls']),key)
        if method in [G,B]:
            need(read(cell/'contract.json')==CONTRACT,key)
            settings = row.get('binary_json',{}).get('settings',{})
            defaults.append(settings.get('cpuThreads'))
            need(settings.get('hardwareAcceleration')==(method==G),key)
            detail = compresso_receipt(folder,row)
            if detail:
                detailed.append(detail)
                if detail['gpu_requested']!=detail['graphics_card_logged']:
                    warnings.append(f'{key} GPU request and observed NVENC log differ.')
            else:
                warnings.append(f'No internal CompressO log matched {key}.')
        probe_check(cell,row)
        score = read(cell/'score.json')
        # Archived sessions predate matrix probing. Verify the exact graph they used.
        score_expected,fps = score_cmd(clip,cell,legacy='color_space' not in clip)
        check_flags(score['cmd'])
        need(score['rc']==0 and score['cmd']==score_expected and row['sample_fps']==fps and row['model']==MODEL,key)
        results = metrics(read(cell/'vmaf.json'))
        need(all(row[k]==v for k,v in results.items()), 'VMAF mismatch '+key)
        if abs(row['scored_frames']-clip['duration']*fps)>2:
            warnings.append(f"{key} scored {row['scored_frames']} frames against {clip['duration']*fps:.1f} expected.")
        if abs(row['output']['duration']-clip['duration'])>.15:
            warnings.append(f"{key} duration differs by {row['output']['duration']-clip['duration']:+.3f} s.")
        if not row['audio']:
            warnings.append(f'{key} has no audio.')
        elif row['output']['audio_channels']!=clip['audio_channels']:
            warnings.append(f"{LABEL[method]} on {SHORT[cid]} changed the audio from {clip['audio_channels']} channels to {row['output']['audio_channels']}.")
        if method==S:
            log = (cell/'encode1.stderr').read_text(encoding='utf-8',errors='replace')
            crops = re.findall(r'crop[ =:]+(\d+[/ :]\d+[/ :]\d+[/ :]\d+)',log,re.I)
            changed = [s for s in crops if re.search('[1-9]',s)]
            if changed:
                warnings.append(f"HandBrake Social on {SHORT[cid]} reported crop {changed[-1]}. "
                                "The full-reference comparison stretches the stored output to the source grid. "
                                "This can penalize displaced text, so a low score alone cannot establish legibility.")
        if method!=N:
            comparisons.append(compare(clip,method,history[cid,method],row))
        payload.add((cid,method))
    return dict(planned=len(plan), attempted=len(keys), scored=len(payload), timed_calls=n_calls,
                thread_overrides=0, serial=True, observed_masks=sorted(masks), process_observations=members,
                observed_executables=dict(seen), same_environment=True, cpu_samples=samples,
                compresso_reported_cpuThreads=defaults, compresso_app_logs=detailed, warnings=warnings, failures=errors,
                report_script_sha256=sha(__file__)), comparisons

def total_s(rows):
    return Decimal(sum(x['wall_ns'] for x in rows))/10**9


def summary(data):
    groups = {}
    for part,cids,methods in PARTS:
        items = {}
        for m in methods:
            batch = [r for r in data['rows'] if r['method']==m and r['clip'] in cids and 'error' not in r]
            if not batch:
                continue
            items[m] = dict(n=len(batch), cap=sum(r['cap_pass'] for r in batch),
                            stripped=sum(r['gps_stripped'] for r in batch), audio=sum(r['audio'] for r in batch),
                            total_s=float(total_s(batch)), mean=statistics.fmean(r['vmaf'] for r in batch),
                            p10=statistics.fmean(r['p10_vmaf'] for r in batch))
        groups[part] = items
    return groups


def comparisons(data):
    """Same-input wins. Never pool CPU with GPU time, or combine a codec's quality with another's speed."""
    idx = {(r['clip'],r['method']):r for r in data['rows'] if 'error' not in r}
    pairs = []
    for part,cids,methods in PARTS:
        for ref in [H,E,C,A]:
            if ref not in methods:
                continue
            for alternative in ([N,G,V] if ref in [H,E] else [X,B,M,S]):
                matches = [(c,idx[c,ref],idx[c,alternative]) for c in cids if (c,ref) in idx and (c,alternative) in idx]
                if not matches:
                    continue
                pairs.append(dict(part=part,reference=ref,alternative=alternative,matched=[c for c,a,b in matches],
                                  reference_seconds=float(total_s([a for c,a,b in matches])),
                                  alternative_seconds=float(total_s([b for c,a,b in matches])),
                                  alternative_faster=[c for c,a,b in matches if b['seconds']<a['seconds']],
                                  alternative_higher_mean=[c for c,a,b in matches if b['vmaf']>a['vmaf']],
                                  alternative_higher_p10=[c for c,a,b in matches if b['p10_vmaf']>a['p10_vmaf']],
                                  alternative_fits=[c for c,a,b in matches if b['cap_pass']],
                                  alternative_gps_removed=[c for c,a,b in matches if b['gps_stripped']]))
    return pairs


def template(calls, clip):
    out = []
    for call in calls:
        cmd = call['cmd'].copy()
        for i,s in enumerate(cmd):
            if s==clip['path']:
                cmd[i]='{INPUT}'
            elif s.lower().endswith('.exe'):
                cmd[i]=Path(s).name
            elif s.startswith('--contract='):
                cmd[i]='--contract={CONTRACT}'
            elif s.startswith('--output='):
                cmd[i]='--output={OUTPUT}'
            elif Path(s).name=='out.mp4':
                cmd[i]='{OUTPUT}'
            elif cmd[i-1]=='-b:v':
                cmd[i]='{FF_KBPS}k'
            elif cmd[i-1]=='-b':
                cmd[i]='{HB_KBPS}'
        out.append('§'+sp.list2cmdline(cmd)+'§')
    return '<br>'.join(out)


def headline(data, idx):
    lines = []
    for part, cids, methods in PARTS:
        for m in [N,G,B,S,M,X,V]:
            if m not in methods:
                continue
            matches = [(cid,idx[cid,m],idx[cid,H]) for cid in cids if (cid,m) in idx and (cid,H) in idx]
            faster = [SHORT[c]+(' (over cap)' if not a['cap_pass'] else '') for c,a,b in matches if a['seconds']<b['seconds']]
            better = [SHORT[c]+(' (over cap)' if not a['cap_pass'] else '') for c,a,b in matches if a['vmaf']>b['vmaf']]
            stronger = [SHORT[c]+(' (over cap)' if not a['cap_pass'] else '') for c,a,b in matches if a['p10_vmaf']>b['p10_vmaf']]
            if faster or better or stronger:
                facts = []
                if faster:
                    facts.append('finished faster on '+', '.join(faster))
                if better:
                    facts.append(('scored higher on mean VMAF and p10 for ' if stronger==better else 'scored higher on mean VMAF for ')+', '.join(better))
                if stronger and stronger!=better:
                    facts.append('scored higher on p10 for '+', '.join(stronger))
                lines.append(f"- **{part} · {LABEL[m]} {' and '.join(facts)}.**")
    return lines


def render(data):
    audit = data['audit']
    rows = data['rows']
    idx = {(r['clip'],r['method']):r for r in rows if 'error' not in r}
    first = next(iter(data['sessions'].values()))
    gpu = first['gpu']
    n = len(idx)
    fast = [(SHORT[c],idx[c,N],idx[c,H]) for c in SHORT if (c,N) in idx and (c,H) in idx]
    lines = ['# ByteCapBench · Equal application thread defaults at 10,000,000 bytes','']
    if fast:
        a,b = [total_s([pair[i] for pair in fast]) for i in [1,2]]
        k = sum(ff['seconds']<vs['seconds'] for _,ff,vs in fast)
        fits = sum(ff['cap_pass'] for _,ff,_ in fast)
        leaks = sum(ff['gps_leak'] for _,ff,_ in fast)
        lines += [f'**Stock FFmpeg NVENC was faster than Video Shrink GPU H.264 on {k}/{len(fast)} matched inputs. '
                  f'It took {a} s in total versus {b} s. It fit {fits}/{len(fast)} files and retained GPS on {leaks}/{len(fast)}.**','']
    if all((c,m) in idx for c in MP4 for m in [H,E,G,N]):
        s = data['summary']['A']
        comparison = 'were nearly tied on' if abs(s[G]['mean']-s[H]['mean'])<.1 else 'differed on'
        lines += [f"**Across the four MP4s, CompressO GPU and Video Shrink H.264 {comparison} mean VMAF "
                  f"({s[G]['mean']:.6f} versus {s[H]['mean']:.6f}).** "
                  f"Video Shrink H.265 averaged {s[E]['mean']:.6f}. "
                  f"Total GPU times were {s[N]['total_s']} s for stock FFmpeg, {s[H]['total_s']} s for Video Shrink H.264, "
                  f"{s[E]['total_s']} s for H.265 and {s[G]['total_s']} s for CompressO.",'']
    if all((c,m) in idx for c in EXTRA for m in [H,E,G,N,X,S]):
        b = data['summary']['B']
        lead = max([H,E,G,N,X,S], key=lambda m:b[m]['mean'])
        lines += [f"**{LABEL[lead]} led the three non-MP4 inputs on mean VMAF at {b[lead]['mean']:.6f}.** "
                  f"Video Shrink H.264 scored {b[H]['mean']:.6f} and H.265 scored {b[E]['mean']:.6f}. "
                  f"On the UI WebM alone, stock two-pass FFmpeg scored {idx['webm',X]['vmaf']:.6f} "
                  f"and CompressO GPU scored {idx['webm',G]['vmaf']:.6f}.",'']
    if ('webm',S) in idx and idx['webm',S]['vmaf']==0:
        lines += [f"**HandBrake Social scored zero on all {idx['webm',S]['scored_frames']} UI WebM samples.** "
                  "Its automatic crop shifted the comparison grid. Treat that score and HandBrake’s three-clip average with caution.",'']
    if all((c,m) in idx for c in MP4 for m in [C,A,S,M,X,B]):
        cpu = [C,A,S,M,X,B]
        fastest = min(cpu,key=lambda m:data['summary']['A'][m]['total_s'])
        best = max(cpu,key=lambda m:data['summary']['A'][m]['mean'])
        lines += [f"**Among the CPU modes on all four MP4s, {LABEL[fastest]} was fastest at "
                  f"{data['summary']['A'][fastest]['total_s']} s. {LABEL[best]} had the highest mean VMAF "
                  f"at {data['summary']['A'][best]['mean']:.6f}.**",'']
        lines += [f"Video Shrink CPU H.264 took {s[C]['total_s']} s and averaged {s[C]['mean']:.6f} VMAF. "
                  f"HandBrake Social averaged {s[S]['mean']:.6f}. Both fit all {len(MP4)} MP4s and removed GPS."
                  if all(s[m]['cap']==s[m]['stripped']==len(MP4) for m in [C,S]) else
                  'See the CPU comparisons below for the fit and GPS counts.','']
    for (c,m),r in idx.items():
        if not r['cap_pass']:
            lines += [f"**{LABEL[m]} missed the cap on {SHORT[c]} by {r['bytes']-CAP:,} bytes.** "
                      f"Its {r['bytes']:,}-byte result remains in the tables.",'']
    lines += [f"**{n} outputs scored from {audit['attempted']} attempts.** "
              f"{sum(x['cap_pass'] for x in idx.values())} met the cap. "
              f"{sum(x['gps_leak'] for x in idx.values())} retained the GPS marker. "
              f"{sum(x['audio'] for x in idx.values())} contained an audio stream. "
              f"All timed launches used the same Windows CPU mask, §0x0F§, on {gpu}.",
              '']
    if audit['attempted']<audit['planned'] or audit['failures']:
        lines += [f"**Coverage is partial.** {audit['planned']-audit['attempted']} planned cells have no timing. "
                  f"{len(audit['failures'])} attempts lacked a verified score. Missing cells are listed below.",'']
    lines += ['## Exact Commands Verified','',
              f"Checked **{audit['timed_calls']} launches** across the recorded cells. "
              f"**Zero application thread overrides**. Live checks covered {audit['process_observations']} process records. "
              "Every sampled mask matched §0x0F§. A nested Windows Job Object applied the mask before startup. "
              "The table uses executable names and placeholders for paths and calculated rates. "
              "Each row in [results.json](results.json) includes the complete command, argument vector, working directory, timestamps, CPU samples and a reference to the exact environment.",
              '', '| Mode | Launch template |','|---|---|']
    for method in LABEL:
        r = next((r for r in rows if r['method']==method),None)
        if r:
            text = template(r['calls'],data['clips'][r['clip']])
            lines.append(f'| {LABEL[method]} | {text} |')
    lines += ['', '§INPUT§ is the same existing file for every tool on a clip. §OUTPUT§ is a fresh MP4. '
              'CompressO 4.3.0 received this one-shot contract with metadata stripping enabled.','',
              '§§§json',json.dumps(CONTRACT),'§§§','',
              'Both FFmpeg modes use §floor((80,000 / duration_s − 128) × 0.96)§ kb/s for video. '
              'HandBrake manual uses §floor((80,000 / duration_s − 160) × 0.95)§ kb/s. '
              'Duration is rounded to milliseconds as in the earlier run. HandBrake Social uses its built-in target. '
              'Application thread settings were left at defaults. Codec, hardware and target choices remain explicit. '
              'Stock FFmpeg has no metadata removal option in either recipe.', '',
              '## What was measured','',
              f"- {first['versions']['ff'].split(' Copyright')[0]}. HandBrakeCLI 1.12.0. CompressO 4.3.0. "
              "The archived §a801bdd§ release executable identifies itself as **2.0.0**. "
              f"The copy used here has SHA-256 §{first['sha256'][str(TOOLS['vs'])]}§. "
              "The brief called this build v1.1. The results apply to the pinned binary.",
              '- The v1 comparison uses the archived §v1-run.exe§ command-line adapter. Its encoder modules match tag §v1.0.1§ '
              '(§ef29144§). The desktop release has no bench entry point.',
              '- The archived MP4 names and hashes identify the public slices. Bunny and WING IT! differ in size from the estimates in the brief. '
              'The MOV is a shorter HEVC transcode. The WebM is an existing deterministic code render with Opus audio. All seven files exceed the cap.',
              '- One application at a time under §rs run --priority high --cpu 4 --gpu 2G --ram 5G§. The GPU group rotates the starting command across inputs. '
              'All tools inherited the same private profile and staged dependencies. The supervisor set OMP, MKL, OpenBLAS and NumExpr thread variables to 4. '
              f"The CompressO app logged §cpuThreads=None§ for {len(audit['compresso_app_logs'])} jobs. Its logged internal commands were checked separately.",
              '- Wall time runs from launch through exit, including internal startup, probing, retries and both FFmpeg passes. '
              'Independent probes and scoring are outside those intervals. CPU percentages measure the whole host via GetSystemTimes. '
              'Before covers about 550 ms and during uses about 400 ms samples including the benchmark itself. Other workloads can use the same CPUs.',
              '- Each produced MP4 was checked with ffprobe and a byte scan for the seeded GPS coordinate. '
              'The GPS test checks stream and container tags and independently decodes the binary 16.16 coordinates in MP4 §loci§ atoms. Presence of audio verifies a stream only.',
              '- VMAF uses §vmaf_v0.6.1§ on the original display grid, Lanczos scaling, YUV420p, relative start timestamps, '
              '4 samples/s on longer clips and 10 samples/s on the 30 s WebM. The p10 column is the linearly interpolated tenth percentile. '
              'Each group average gives each clip equal weight. The per-clip mean and p10 use the saved frame scores without prior rounding.',
              ('- When the HD source has no color matrix, both inputs are labeled BT.709 before scaling.'
               if all('color_space' in clip for clip in data['clips'].values()) else
               '- This archived run predates the BT.709 correction for sources without a color matrix.'),
              '', '| Input | Bytes | Seconds | Picture, fps | Streams | SHA-256 |','|---|---:|---:|---|---|---|']
    for c,clip in data['clips'].items():
        lines.append(f"| §{Path(clip['path']).name}§ | {clip['bytes']:,} | {clip['duration']} | {clip['width']}×{clip['height']} {clip['fps']} | "
                     f"{clip['video_codec']} + {clip['audio_codec']} | §{clip['sha256']}§ |")
    lines += ['']
    for c in MP4+['webm']:
        src = data['clips'][c]['source']
        lines.append(f"- [{SHORT[c]}]({src['source_url'].split(' ')[0]}) · {src['attribution']} · {src['slice_spec']}")
    lines += ['- The MOV uses the first 40 seconds of the Bunny excerpt. The MKV remuxes Charge. The UI WebM has a 10 MB cap here, overriding the 5 MB target in the source MP4 manifest.']
    for part,cids,methods in PARTS:
        group = data['summary'][part]
        lines += ['', '## Part '+part+(' · Public MP4s' if part=='A' else ' · MKV, MOV and WebM'),'',
                  'Group totals include every scored output, including any oversize files. Compare totals only for identical input sets.','',
                  '| Method | Scored | In cap | Wall s | Mean VMAF | Mean p10 | GPS removed | Audio |',
                  '|---|---:|---:|---:|---:|---:|---:|---:|']
        for m in methods:
            if m not in group:
                continue
            t = group[m]
            lines.append(f"| {LABEL[m]} | {t['n']}/{len(cids)} | {t['cap']} | {t['total_s']} | "
                         f"{t['mean']:.6f} | {t['p10']:.6f} | {t['stripped']} | {t['audio']} |")
        for c in cids:
            if not any((c,m) in idx for m in methods):
                continue
            lines += ['',f'### {SHORT[c]}','',
                      '| Mode | Wall s | Bytes | Cap | Mean VMAF | p10 | Samples | Video | Audio | GPS | CPU % before → during |',
                      '|---|---:|---:|---|---:|---:|---:|---|---|---|---:|']
            for m in methods:
                if (c,m) not in idx:
                    continue
                r = idx[c,m]
                o = r['output']
                cap = 'Pass' if r['cap_pass'] else f"**Over by {r['bytes']-CAP:,} B**"
                gps = '**Kept**' if r['gps_leak'] else 'Gone'
                lines.append(f"| [{METHODS[m]}]({c}__{m}/row.json) | {r['seconds']} | {r['bytes']:,} | {cap} | "
                             f"{r['vmaf']} | {r['p10_vmaf']} | {r['scored_frames']} | "
                             f"{o['video_codec']} {o['width']}×{o['height']} {o['fps']} | {o['audio_codec']} {o['audio_channels']}ch | "
                             f"{gps} | {r['host_cpu_before_pct']:.2f} → {r['host_cpu_during_pct']:.2f} |")


    lines += ['', '## Results above the Video Shrink GPU H.264 default','',
              'These comparisons use Video Shrink GPU H.264 as the reference. Each is a single observation.',
              '', *headline(data,idx),'', '## Matched GPU and CPU comparisons','',
              'Each count gives the number of inputs on which the alternative beat the named Video Shrink mode. '
              'Only matched clips count. Speed and quality include files above the cap. The fit and GPS columns show how often the alternative met each condition.','',
              '| Part | VS mode | Alternative | Matches | VS s | Alternative s | Alternative faster | Higher mean | Higher p10 | Alternative fits | GPS removed |',
              '|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|']
    for p in data['matched_comparisons']:
        lines.append(f"| {p['part']} | {METHODS[p['reference']]} | {METHODS[p['alternative']]} | {len(p['matched'])} | "
                     f"{p['reference_seconds']} | {p['alternative_seconds']} | {len(p['alternative_faster'])} | "
                     f"{len(p['alternative_higher_mean'])} | {len(p['alternative_higher_p10'])} | {len(p['alternative_fits'])} | "
                     f"{len(p['alternative_gps_removed'])} |")
    lines += ['', '## Before and after','',
              '**These are observed changes between runs.** The previous runs lack matched host-load traces and the new run pins all tools to four logical CPUs. '
              'Several methods had no original application limit. Their timing changes show why the difference cannot be assigned solely to removing flags. '
              'The archived FFmpeg option preceded the input, so it constrained decoding. HandBrake manual constrained the x264 encoder. '
              'CompressO was given a maximum. An absent value in its new JSON receipt means the CLI did not report a thread selection.',
              '', 'The comparison uses identical input hashes and matching recipes after normalizing paths and removing the previous thread options. '
              'Each ratio divides old time by new time. Values above 1 indicate a faster rerun. Stock NVENC had no previous measurement.', '',
              '| Part | Mode | Matched | Previous setting | Before s | After s | Δ s | Old / new |',
              '|---|---|---:|---|---:|---:|---:|---:|']
    for part,cids,methods in PARTS:
        for m in methods:
            batch = [r for r in data['before_after'] if r['clip'] in cids and r['method']==m]
            if not batch:
                continue
            b,a = [sum(Decimal(str(r[k])) for r in batch) for k in ['before_s','after_s']]
            setting = batch[0]['scope']+(' '+str(batch[0]['prior_limit']) if batch[0]['prior_limit'] else '')
            lines += [f"| {part} | {LABEL[m]} | {len(batch)} | {setting} | {b} | {a} | {a-b:+} | {b/a:.4f}× |"]
    lines += ['', '### Individual timing changes','',
              '| Clip | Mode | Before s | After s | Δ s | Δ elapsed % | Old / new |',
              '|---|---|---:|---:|---:|---:|---:|']
    for r in data['before_after']:
        lines.append(f"| {SHORT[r['clip']]} | {METHODS[r['method']]} | {r['before_s']} | {r['after_s']} | "
                     f"{r['delta_s']:+} | {r['delta_pct']:+.2f}% | {r['ratio_old_over_new']:.4f}× |")
    lines += ['', '## Evidence and reproduction','',
              'The source records are [MP4 history](../work_public_rc3/master_shootout.json) and '
              '[non-MP4 history](../multiformat_diverse/results.json). Command logs, per-frame VMAF JSON, ffprobe logs and outputs sit beside each linked row. '
              'The complete environment, release hashes, prior file hashes and launch order are in [results.json](results.json).',
              '', 'Run from the original QA directory with Python 3.11 x64, the archived inputs, local application packages and the resource supervisor installed. '
              'The first command audits the saved files. The second runs the full 62-cell matrix in a new dated folder. '
              'Keep §fair_report.py§ and §fair_windows.py§ beside the runner.','',
              '§§§powershell','py -3.11 -B run_bytecapbench_fair.py --verify',
              'py -3.11 -B run_bytecapbench_fair.py --fresh','§§§','',
              '## Facts worth keeping','',
              f"- {audit['scored']} independently probed and scored outputs. The audit counted {audit['cpu_samples']:,} during-encode host CPU samples.",
              f"- Host utilization before launch ranged from {min(r['host_cpu_before_pct'] for r in rows):.2f}% to {max(r['host_cpu_before_pct'] for r in rows):.2f}%. "
              f"During encoding the per-cell averages ranged from {min(r['host_cpu_during_pct'] for r in rows):.2f}% to {max(r['host_cpu_during_pct'] for r in rows):.2f}%.",
              f"- {len(data['before_after'])} historical pairs matched by input hash and normalized command.",
              '- VMAF measures picture fidelity. The cap, audio presence, geometry and GPS checks are independent.']
    if all((c,m) in idx for c in MP4 for m in [H,V]):
        old, new = [[idx[c,m] for c in MP4] for m in [V,H]]
        delta = statistics.fmean(a['vmaf']-b['vmaf'] for a,b in zip(new,old))
        lines.append(f"- From the v1 adapter to the pinned default, MP4 time changed from {total_s(old)} s to {total_s(new)} s. "
                     f"Mean VMAF changed by {delta:+.6f} points.")
    if (MP4[0],H) in idx and ('mkv',H) in idx:
        lines.append(f"- Charge is a useful timing check. The default took {idx[MP4[0],H]['seconds']} s on the first MP4 "
                     f"and {idx['mkv',H]['seconds']} s on the later MKV remux. Startup, cache state and concurrent load were not isolated.")
    if audit['warnings']:
        start = lines.index('## Facts worth keeping')
        lines[start:start] = ['## Output and measurement notes','', *['- '+w for w in audit['warnings']], '']
    lines += ['', '## Could not check','',
              '- Single observations do not establish an isolated thread-setting effect or a repeatable speed ranking. '
              'This was a shared RTX desktop. Four logical processors here do not simulate a different laptop.',
              '- The kernel limit covers descendants. Sampling can miss very short processes. The command audit covers harness launches and '
              'available CompressO command logs. Other options chosen internally by each application may be unobservable.',
              '- The headless v1 adapter does not measure GUI startup. The media checks do not establish perceptual audio quality, sync or removal of every private tag.']
    for e in audit['failures']:
        lines.append(f"- **Failed** §{e['cell']}§. {e['reason']}")
    attempted = {(r['clip'],r['method']) for r in rows}
    for m in LABEL:
        missing = [SHORT[c] for c,method in schedule() if method==m and (c,m) not in attempted]
        if missing:
            lines.append('- No result for '+LABEL[m]+' on '+', '.join(missing)+('' if missing[-1]=='WING IT!' else '.'))
    return ('\n'.join(lines)+'\n').replace('§',chr(96))


def verify_and_report(folder, complete=True, snapshot=False):
    data = read(folder/'results.json')
    if len(data['rows'])<len(list(schedule())) and (folder/'finish_after_cell').exists():
        complete = False
        data['stop_reason'] = (folder/'finish_after_cell').read_text(encoding='utf-8').strip()
        for info in data['sessions'].values():
            for path,digest in info['sha256'].items():
                need(sha(path)==digest,'File changed '+path)
        for clip in data['clips'].values():
            need(sha(clip['path'])==clip['sha256'],clip['id'])
    data['audit'],data['before_after'] = audit(folder,data,complete)
    data['summary'] = summary(data)
    data['matched_comparisons'] = comparisons(data)
    text = render(data)
    if (folder/'compare.html').exists() and len(data['rows'])==len(list(schedule())):
        text = text.replace('## Exact Commands Verified','[Compare speed, VMAF and cap compliance by input set](compare.html)\n\n## Exact Commands Verified')
    if data.get('stop_reason'):
        text = text.replace('**Coverage is partial.**','**Coverage is partial.** '+data['stop_reason'])
    if not snapshot:
        write(folder/'results.json',data)
    if len(data['rows']) in (20,32,46,48,56,62):
        write(folder/f"checkpoint_{len(data['rows'])}.json",data)
    report = folder/'FAIR_BENCHMARK_REPORT.md'
    tmp = report.with_suffix('.partial' if snapshot else '.tmp')
    tmp.write_text(text,encoding='utf-8')
    tmp.replace(report)
    print({k:v for k,v in data['audit'].items() if k!='compresso_app_logs'},flush=True)
