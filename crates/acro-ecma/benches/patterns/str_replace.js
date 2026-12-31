(()=>{ const s='hello world foo bar'; let n=0; for(let i=0;i<50000;i++) n+=s.replace('foo','quux').replace(/o/g,'0').length; return n; })()
