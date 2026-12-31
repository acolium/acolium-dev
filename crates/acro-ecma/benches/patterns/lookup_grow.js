(()=>{ const p={}; const a=Object.create(p); let n=0; for(let i=0;i<30000;i++){ if(a.zzz===undefined) n++; if(i%64==0)p['k'+(i>>6)]=1;} return n; })()
