(()=>{ let n=0; for(let i=0;i<60000;i++){const o=Object.assign({},{a:i,b:2},{c:3}); n+=o.a+o.c} return n; })()
