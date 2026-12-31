(()=>{ const o={a:1,b:2,c:3,d:4}; let n=0; for(let i=0;i<30000;i++) for(const [k,v] of Object.entries(o)) n+=v+k.length; return n; })()
