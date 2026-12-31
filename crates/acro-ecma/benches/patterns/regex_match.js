(()=>{ const r=/(\w+)@(\w+)\.com/; let n=0; for(let i=0;i<40000;i++){const m='mail bob@example.com now'.match(r); n+=m[1].length+m.index} return n; })()
