import json,subprocess,re
for r in ['Shall','shtar']:
    for i in json.loads(subprocess.check_output(['gh','issue','list','-R','SYKhayyat/'+r,'--state','open','--limit','200','--json','number,title,body,comments'])):
        t=f"# {r} #{i['number']}: {i['title']}\n\n{i['body']}\n"+''.join('\n---\n'+c['body'] for c in i['comments'])
        open(f"fix/issues/{r}-{i['number']}.md",'w').write(t)
        c=re.search(r'(?is)^\W*cause\b.*?(?=\n###|\n<details|\Z)',t,re.M)
        f=sorted(set(re.findall(r'[\w/.-]+\.(?:rs|lisp|yaml|toml|md|sh)(?::\d+)?',c.group(0) if c else '')))
        print(r,i['number'],i['title'][:75],'|',' '.join(f[:5]))
