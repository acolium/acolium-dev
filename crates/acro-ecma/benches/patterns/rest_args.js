(()=>{ const f=(a,...r)=>a+r.length; let n=0; for(let i=0;i<150000;i++) n+=f(i,1,2,3); return n; })()
