(()=>{ const w=new WeakMap; const ks=Array.from({length:100},()=>({})); let n=0; for(let i=0;i<100000;i++){w.set(ks[i%100],i); n+=w.get(ks[(i+1)%100])||0} return n; })()
