(()=>{ const s='a,b,c,d,e,f,g,h'; let n=0; for(let i=0;i<30000;i++) n+=s.split(',').join('-').length; return n; })()
