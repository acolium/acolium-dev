(()=>{ const f=async x=>{const y=await x; return y}; let n=0; for(let i=0;i<30000;i++){f(i); n++} return n; })()
