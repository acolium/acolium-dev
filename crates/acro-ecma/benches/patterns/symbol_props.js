(()=>{ const s=Symbol('s'); let n=0; for(let i=0;i<150000;i++){const o={[s]:i}; n+=o[s]} return n; })()
