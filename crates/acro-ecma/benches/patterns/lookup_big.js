(()=>{ const p={}; for(let i=0;i<60;i++) p['k'+i]=i; const a=Object.create(p); let n=0; for(let i=0;i<300000;i++){ if(a.zzz===undefined) n++; } return n; })()
