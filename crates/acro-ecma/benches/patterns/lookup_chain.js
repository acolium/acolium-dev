(()=>{ const a=Object.create(Object.create(Object.create({x:1}))); let n=0; for(let i=0;i<300000;i++){ if(a.zzz===undefined) n++; } return n; })()
