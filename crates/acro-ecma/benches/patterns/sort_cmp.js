(()=>{ const b=Array.from({length:200},(_, i)=>({k:(i*7919)%200})); let n=0; for(let i=0;i<150;i++){n+=b.slice().sort((x,y)=>x.k-y.k)[5].k} return n; })()
