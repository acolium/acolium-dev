(()=>{ let n=0; for(let i=0;i<30000;i++) n+=Object.fromEntries([['a',i],['b',2]]).a; return n; })()
