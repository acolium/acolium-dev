(()=>{ const o={a:1,b:2}; const k=['a','b','c','d']; let n=0; for(let i=0;i<200000;i++) if(o.hasOwnProperty(k[i&3])) n++; if(Object.hasOwn(o,'a')) n++; return n; })()
