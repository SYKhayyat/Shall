import subprocess,os
H='/home/shaul/shall-hunt'; F=H+'/fix'
groups={ # name: (repo, issues)
 'links':('Shall',[336,341,342,378,379]),
 'model':('Shall',[339,343,376,377,380]),
 'backends':('Shall',[344,345,351,357,360,361,370,371,372]),
 'txn':('Shall',[337,340,347,348,349,350]),
 'resources':('Shall',[338,352,353,354,355,356,358,359,374]),
 'commands':('Shall',[346,362,363,364,365,366,367,368,373,375]),
 'sh-engine':('shtar',[40,41,50,51,52,53,54]),
 'sh-cli':('shtar',[42,43,44,45,46,47,48,49,55]),
}
all_=sorted(i for r,l in groups.values() for i in l); assert len(all_)==60==len(set(all_))
rules={'Shall':'''- Read CLAUDE.md first and follow it (comments rule, NO LEGACY, fix the whole family, every removal goes through the guard).
- WRITE ONLY. Do not run cargo, rustc or any build or test: another step builds everything afterwards. So read signatures carefully and make sure what you write type-checks, on Linux, macOS and Windows.
- A new file under tests/ must be listed as a `mod` in tests/main.rs or it never runs.
- Never edit docs/spec/target-state.md. Do not answer an item that docs/spec/decisions.md calls open. If a fix needs such a ruling, take no decision: skip it and say so in your report.''',
'shtar':'''- Read README.org and the test harness (test/, Makefile) first; match the code's existing style.
- You may run shtar's tests with the installed sbcl if they work as is (always with `timeout 600`). Do not run nix, do not use the network, and never run shtar against the real machine: only with a temporary HOME and the stubs in test/stub.sh.'''}
for n,(r,l) in groups.items():
    w=f'{F}/w-{n}'
    if not os.path.exists(w):
        subprocess.run(['git','-C',f'{H}/{r}','worktree','add','-q','-b',f'fix/{n}',w,'origin/main'],check=True)
    open(f'{F}/tasks/{n}.md','w').write(f'''# Fix {len(l)} bugs in {r}

Work only in {w} (a git worktree, branch fix/{n}). Edit nothing outside it except your report.
Other workers are fixing other bugs in other worktrees at the same time; touch only what your bugs need.

The issues are files, read each fully (notes on how it was checked included):
{chr(10).join(f"- {F}/issues/{r}-{i}.md" for i in l)}

## Rules
{rules[r]}
- Fix the cause cleanly, not the symptom. Fix siblings of the same bug in the same change. Prefer deleting to adding.
- Add a regression test for each fix that would fail without it, in the existing test style.
- Some findings may be wrong or intended. Check against the code, docs and tests; if so, change nothing and say why.
- Never run pkill or killall. Never push. Never use `git stash`.
- One commit per bug (or per tightly linked pair), committed by path, subject naming the symptom, ending `(#N)`.

## Report
Append to {F}/reports/{n}.md after each issue: issue number, FIXED / NOT A BUG / NEEDS OWNER RULING, the commit, the sibling sites you checked, and anything you are unsure will compile or behaves differently for users.
When every issue is handled, create the empty file {F}/reports/{n}.done as your very last action.
''')
    print(n,r,len(l))
