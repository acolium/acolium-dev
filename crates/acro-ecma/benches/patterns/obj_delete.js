(()=>{ let n=0; for(let i=0;i<100000;i++){const o={a:1,b:2,c:3}; delete o.a; n+=o.b+('a' in o?1:0)} return n; })()
