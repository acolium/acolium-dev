(()=>{ const o={a:1,b:2,c:3,d:4,e:5}; let n=0; for(let i=0;i<50000;i++) for(const k in o) n+=o[k]; return n; })()
