#!/usr/bin/env python3
"""file.py [--go] REPORT... — one GitHub issue per finding; filed.tsv stops repeats."""
import re, sys, os, subprocess, time, glob
go = '--go' in sys.argv; names = [a for a in sys.argv[1:] if a != '--go']
def blocks(path):
    out, cur, fence = [], None, False
    for line in open(path, errors='replace'):
        if line.lstrip().startswith('```'): fence = not fence
        if not fence and line.startswith('### '): cur = [line[4:].strip(), '']; out.append(cur); continue
        if not fence and re.match(r'#{1,2} ', line): cur = None; continue
        if cur: cur[1] += line
    return out
def key(t): return re.sub(r'[^a-z0-9]', '', t.split(' — ', 1)[-1].lower())[-40:]
verdicts = {}
for f in glob.glob('reports/verify*.md'):
    for t, body in blocks(f):
        v = t.split(' — ')[0]; rest = t[len(v)+3:]
        verdicts[key(rest)] = (v, body)
mine = {  # rechecked by Claude
 'max_total_changes': 'reproduced again by Claude', 'deletes a different': 'reproduced again by Claude',

 'rollback --dry-run': 'reproduced again by Claude', 'torn (non-UTF-8) WAL': 'reproduced again by Claude',
 'execute --yes': 'reproduced again by Claude', 'last `firewall:`': 'cause confirmed by Claude reading the code (not re-driven)',
 'cannot pin versions': 'cause confirmed by Claude reading the code (not re-driven)', '@after_install': 'cause confirmed by Claude reading the code (not re-driven)',
 '@target=~': 'rechecked by Claude: **only happens if `/home` is writable by the user**. With a normal root-owned `/home` it fails with "Permission denied" and nothing is lost',
 'pre-existing dotfile': 'reproduced again by Claude. The skeptic calls it intended; Shall by contrast backs the file up first',
}
def clean(s):
    s = s.replace('/home/shaul/shall-hunt', '$HUNT').replace('/home/shaul', '$HOME')
    return re.sub(r'\bshaul\b', 'u', s)
done = set(l.split('\t')[0] for l in open('filed.tsv')) if os.path.exists('filed.tsv') else set()
note = """_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._
"""
for n in names:
    for title, body in blocks(f'reports/{n}.md'):
        v = verdicts.get(key(title))
        sev, short = title.split(' — ', 1) if ' — ' in title else ('', title)
        repo = 'shtar' if n == 'shtar' or short.startswith('shtar') else 'Shall'
        if n == 'realapt': status0 = 'found on a real Debian 13 VM with real apt'
        uid = f'{n}:{key(title)}'
        status = []
        if n == 'realapt': status.append(status0)
        status += [mine[k] for k in mine if k in title]
        if v: status.append(f'skeptic pass: **{v[0]}**')
        if not v and (not status or n == 'realapt'): status.append('**UNVERIFIED**: only the original hunter has looked at this')
        if 'UNREPRODUCED' in title: status.append('**never reproduced**, traced in code only')
        text = f"{note}\n**Severity claimed:** {sev or 'unstated'}\n**Checked:** {'; '.join(status)}\n\n{body.strip()}\n"
        if v: text += f"\n<details><summary>Skeptic's notes</summary>\n\n{v[1].strip()}\n\n</details>\n"
        t, text = clean(short)[:250], clean(text)[:64000]
        print(repo, n, sev, '|', v[0] if v else '-', '|', len(text), t[:70])
        if go and uid not in done:
            r = subprocess.run(['gh','issue','create','-R',f'SYKhayyat/{repo}','--title',t,'--body-file','-'], input=text, text=True, capture_output=True)
            if r.returncode: sys.exit(r.stderr)
            open('filed.tsv','a').write(f'{uid}\t{r.stdout.strip()}\n'); time.sleep(3)
        elif not go: open(f'/tmp/claude-1000/s/682744258894/scratchpad/{repo}-{n}-{key(title)[-20:]}.md','w').write(text)
