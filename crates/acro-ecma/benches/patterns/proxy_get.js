(()=>{ const p=new Proxy({a:1},{get:(t,k)=>t[k]}); let n=0; for(let i=0;i<100000;i++) n+=p.a; return n; })()
