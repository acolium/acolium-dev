(()=>{ const m=new Map; for(let i=0;i<500;i++) m.set('key'+i,i); let n=0; const k=[...m.keys()]; for(let i=0;i<200000;i++) n+=m.get(k[i%500]); return n; })()
