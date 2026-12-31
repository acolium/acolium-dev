(()=>{ const b={a:1,b:2,c:3}; let n=0; for(let i=0;i<80000;i++){const o={...b,d:i,a:2}; n+=o.a+o.d} return n; })()
