"""Windows job limit and measurements used by ByteCapBench. Python 3.11 x64."""
import ctypes as c
from ctypes import wintypes as w
import os
import subprocess as sp
import time
from pathlib import Path

MASK = 0x0f
K = c.WinDLL("kernel32", use_last_error=True)
H, U, P, Z = w.HANDLE, w.DWORD, c.c_void_p, c.c_size_t
ref = c.byref


def api(name, result, *args):
    fn = getattr(K, name)
    fn.restype, fn.argtypes = result, args
    return fn


def check(ok):
    if not ok:
        raise c.WinError(c.get_last_error())
    return ok


class Limits(c.Structure):
    _fields_ = [('process_time', c.c_int64), ('job_time', c.c_int64),
                ('flags', U), ('min_ws', Z), ('max_ws', Z), ('active', U),
                ('affinity', Z), ('priority', U), ('scheduling', U)]


class Members(c.Structure):
    _fields_ = [('assigned', U), ('listed', U), ('pids', Z * 512)]


class Accounting(c.Structure):
    _fields_ = [('user', c.c_int64), ('kernel', c.c_int64),
                ('other', c.c_int64 * 2), ('faults', U), ('count', U),
                ('active', U), ('ended', U)]


create = api('CreateJobObjectW', H, P, w.LPCWSTR)
assign = api('AssignProcessToJobObject', w.BOOL, H, H)
configure = api('SetInformationJobObject', w.BOOL, H, U, P, U)
query = api('QueryInformationJobObject', w.BOOL, H, U, P, U, P)
current = api('GetCurrentProcess', H)
get_mask = api('GetProcessAffinityMask', w.BOOL, H, P, P)
open_process = api('OpenProcess', H, U, w.BOOL, U)
close = api('CloseHandle', w.BOOL, H)
in_job = api('IsProcessInJob', w.BOOL, H, H, P)
image_path = api('QueryFullProcessImageNameW', w.BOOL, H, U, w.LPWSTR, P)
get_times = api('GetSystemTimes', w.BOOL, P, P, P)
get_priority = api('GetPriorityClass', U, H)


def affinity(handle):
    a, s = Z(), Z()
    check(get_mask(handle, ref(a), ref(s)))
    return a.value


def times():
    idle, kernel, user = [c.c_ulonglong() for _ in range(3)]
    check(get_times(ref(idle), ref(kernel), ref(user)))
    return idle.value, kernel.value + user.value


def usage(before, after):
    return 100 * (1 - (after[0] - before[0]) / (after[1] - before[1]))


class Job:
    def __init__(self):
        # This process is the root of a fresh nested job. No breakaway permission.
        # Children are born subject to the mask. No race between startup and pinning.
        self.handle = check(create(None, None))
        info = Limits(flags=0x10, affinity=MASK)  # JOB_OBJECT_LIMIT_AFFINITY
        check(configure(self.handle, 2, ref(info), c.sizeof(info)))
        check(assign(self.handle, current()))
        record = self.read(2, Limits)
        if record.flags != 0x10 or record.affinity != MASK or affinity(current()) != MASK:
            raise RuntimeError("Kernel did not confirm the requested affinity")
        self.info = dict(flags=record.flags, affinity=hex(record.affinity),
                         root_pid=os.getpid(), logical_processors=os.cpu_count())

    def read(self, which, typ):
        result = typ()
        check(query(self.handle, which, ref(result), c.sizeof(result), None))
        return result

    def members(self):
        group = self.read(3, Members)
        return set(group.pids[:group.listed]) - {os.getpid()}

    def observe(self, visible):
        for pid in self.members():
            h = open_process(0x1000, False, pid)
            if not h:
                continue  # Some probes exit before we can open them.
            try:
                inside, length, path = w.BOOL(), U(32768), c.create_unicode_buffer(32768)
                if not in_job(h, self.handle, ref(inside)) or not inside.value:
                    continue
                if not image_path(h, 0, path, ref(length)):
                    continue
                try:
                    mask = affinity(h)
                except OSError:
                    continue
                key = str(pid)
                item = visible.setdefault(key, dict(exe=path.value, masks=[], observations=0,
                                                     priority=get_priority(h)))
                item['observations'] += 1
                if hex(mask) not in item['masks']:
                    item['masks'].append(hex(mask))
            finally:
                close(h)

    def settle(self):
        # CompressO starts an application alongside its CLI. Do not let it overlap
        # the next tool. Report an error if it remains after the command finishes.
        start = time.perf_counter()
        while self.members():
            if time.perf_counter() - start > 45:
                raise RuntimeError(f"Child processes still running: {self.members()}")
            time.sleep(.1)
        return time.perf_counter() - start

    def timed(self, cmd, folder, env, n):
        out = folder / f'encode{n}.stdout'
        err = folder / f'encode{n}.stderr'
        with out.open('xb') as stdout, err.open('xb') as stderr:
            visible, samples = {}, []
            cpu0 = self.read(1, Accounting)
            prev = initial = times()
            start = time.perf_counter_ns()
            with sp.Popen(cmd, cwd=folder, env=env, stdin=sp.DEVNULL, stdout=stdout,
                          stderr=stderr, creationflags=sp.CREATE_NO_WINDOW) as p:
                self.observe(visible)
                while True:
                    try:
                        p.wait(timeout=.4)
                        break
                    except sp.TimeoutExpired:
                        self.observe(visible)
                        now = times()
                        if now[1] > prev[1]:
                            samples.append([time.perf_counter_ns()-start, usage(prev, now)])
                            prev = now
                end = time.perf_counter_ns()
            last = times()
            cpu1 = self.read(1, Accounting)
            if last[1] > prev[1]:
                samples.append([end-start, usage(prev, last)])
        return dict(cmd=cmd, command_line=sp.list2cmdline(cmd), cwd=str(folder),
                    rc=p.returncode, pid=p.pid, start_ns=start, end_ns=end,
                    wall_ns=end-start, seconds=(end-start)/1e9,
                    stdout=out.name, stderr=err.name, processes=visible,
                    processes_created=cpu1.count-cpu0.count,
                    job_cpu_s=(cpu1.kernel+cpu1.user-cpu0.kernel-cpu0.user)/1e7,
                    host_cpu_pct=usage(initial, last), host_cpu_samples_ns_pct=samples)


def before_load():
    first = times()
    time.sleep(.55)
    return usage(first, times())
